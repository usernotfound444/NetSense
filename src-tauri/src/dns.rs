use super::valid_target;
use serde::Serialize;
use std::{
    net::{IpAddr, UdpSocket},
    time::{Duration, Instant},
};
use tauri::State;

#[derive(Serialize)]
pub struct Answer {
    resolver: String,
    record: String,
    elapsed_ms: Option<f64>,
    addresses: Vec<String>,
    error: Option<String>,
}
fn question(name: &str, kind: u16, id: u16) -> Vec<u8> {
    let mut q = Vec::new();
    for x in [id, 0x0100, 1, 0, 0, 0] {
        q.extend_from_slice(&x.to_be_bytes());
    }
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.push(0);
    q.extend_from_slice(&kind.to_be_bytes());
    q.extend_from_slice(&1u16.to_be_bytes());
    q
}
fn skip_name(buf: &[u8], pos: &mut usize) -> Option<()> {
    for _ in 0..128 {
        let n = *buf.get(*pos)?;
        *pos += 1;
        if n == 0 {
            return Some(());
        }
        if n & 0xc0 == 0xc0 {
            buf.get(*pos)?;
            *pos += 1;
            return Some(());
        }
        if n & 0xc0 != 0 || n > 63 {
            return None;
        }
        *pos = pos.checked_add(n as usize)?;
        if *pos > buf.len() {
            return None;
        }
    }
    None
}
fn parse(buf: &[u8], id: u16, kind: u16) -> Option<Vec<String>> {
    let word = |i: usize| Some(u16::from_be_bytes([*buf.get(i)?, *buf.get(i + 1)?]));
    if word(0)? != id || word(2)? & 0x820f != 0x8000 {
        return None;
    }
    let questions = word(4)?;
    let answers = word(6)?;
    let mut p = 12;
    let mut result = Vec::new();
    for _ in 0..questions {
        skip_name(buf, &mut p)?;
        p = p.checked_add(4)?;
        if p > buf.len() {
            return None;
        }
    }
    for _ in 0..answers {
        skip_name(buf, &mut p)?;
        let typ = word(p)?;
        let class = word(p + 2)?;
        let len = word(p + 8)? as usize;
        p += 10;
        let data = buf.get(p..p.checked_add(len)?)?;
        if typ == kind && class == 1 {
            match (typ, len) {
                (1, 4) => result.push(IpAddr::from(<[u8; 4]>::try_from(data).ok()?).to_string()),
                (28, 16) => result.push(IpAddr::from(<[u8; 16]>::try_from(data).ok()?).to_string()),
                _ => {}
            }
        }
        p += len;
    }
    Some(result)
}
fn query(name: &str, resolver: IpAddr, kind: u16) -> Result<(f64, Vec<String>), String> {
    let bind = if resolver.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(bind).map_err(|e| e.to_string())?;
    socket.connect((resolver, 53)).map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    let id = (super::now() & 0xffff) as u16;
    let start = Instant::now();
    socket
        .send(&question(name, kind, id))
        .map_err(|e| e.to_string())?;
    let mut buf = [0u8; 4096];
    let n = socket
        .recv(&mut buf)
        .map_err(|_| "Resolver did not respond within 3 seconds.".to_string())?;
    let answers =
        parse(&buf[..n], id, kind).ok_or("DNS error, truncated reply, or invalid response.")?;
    Ok((start.elapsed().as_secs_f64() * 1000.0, answers))
}
#[tauri::command]
pub async fn dns_compare(
    target: String,
    resolvers: Vec<String>,
    _state: State<'_, super::Shared>,
) -> Result<Vec<Answer>, String> {
    if !valid_target(&target) || resolvers.is_empty() || resolvers.len() > 3 {
        return Err("Enter a hostname and one to three resolver IP addresses.".into());
    }
    let ips = resolvers
        .iter()
        .map(|r| {
            r.parse::<IpAddr>()
                .map_err(|_| "Invalid resolver IP address.".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        for ip in ips {
            for kind in [1, 28] {
                let (elapsed, addresses, error) = match query(&target, ip, kind) {
                    Ok((ms, a)) => (Some(ms), a, None),
                    Err(e) => (None, vec![], Some(e)),
                };
                out.push(Answer {
                    resolver: ip.to_string(),
                    record: if kind == 1 { "A" } else { "AAAA" }.into(),
                    elapsed_ms: elapsed,
                    addresses,
                    error,
                });
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_and_invalid_reply() {
        let q = question("example.com", 1, 42);
        assert_eq!(&q[..4], &[0, 42, 1, 0]);
        assert!(parse(&q, 42, 1).is_none());
        assert!(parse(&[0; 5], 42, 1).is_none());
    }
    #[test]
    fn compressed_answer() {
        let mut q = question("example.com", 1, 42);
        q[2] = 0x81;
        q[3] = 0x80;
        q[7] = 1;
        q.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, 1]);
        assert_eq!(parse(&q, 42, 1).unwrap(), vec!["192.0.2.1"]);
    }
}
