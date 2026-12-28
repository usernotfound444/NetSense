use super::Adapter;

#[cfg(windows)]
mod native {
    use super::Adapter;
    use std::{
        cell::RefCell,
        collections::HashMap,
        net::{Ipv4Addr, Ipv6Addr},
        ptr, slice,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        NetworkManagement::IpHelper::{
            FreeMibTable, GetAdaptersAddresses, GetBestInterface, GetIfTable2,
            IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2, MIB_IF_TABLE2,
        },
        Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS},
    };

    fn wide(v: &[u16]) -> String {
        String::from_utf16_lossy(&v[..v.iter().position(|&c| c == 0).unwrap_or(v.len())])
    }
    unsafe fn address(a: &SOCKET_ADDRESS) -> Option<String> {
        if a.lpSockaddr.is_null() {
            return None;
        }
        match (*a.lpSockaddr).sa_family {
            AF_INET if a.iSockaddrLength as usize >= std::mem::size_of::<SOCKADDR_IN>() => {
                let s = &*(a.lpSockaddr as *const SOCKADDR_IN);
                Some(Ipv4Addr::from(s.sin_addr.S_un.S_addr.to_ne_bytes()).to_string())
            }
            AF_INET6 if a.iSockaddrLength as usize >= std::mem::size_of::<SOCKADDR_IN6>() => {
                let s = &*(a.lpSockaddr as *const SOCKADDR_IN6);
                Some(Ipv6Addr::from(s.sin6_addr.u.Byte).to_string())
            }
            _ => None,
        }
    }
    type AddressMap = HashMap<String, (Vec<String>, Vec<String>, Vec<String>)>;
    thread_local! {
        static CONFIG: RefCell<Option<(Instant, AddressMap)>> = const { RefCell::new(None) };
    }
    unsafe fn addresses() -> AddressMap {
        let mut size = 15000u32;
        let mut buffer = vec![0usize; (size as usize).div_ceil(std::mem::size_of::<usize>())];
        let mut result = HashMap::new();
        for _ in 0..3 {
            let p = buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            let status = GetAdaptersAddresses(0, 0x80, ptr::null(), p, &mut size);
            if status == 111 {
                buffer.resize((size as usize).div_ceil(std::mem::size_of::<usize>()), 0);
                continue;
            }
            if status != 0 {
                return result;
            }
            let mut a = p;
            while !a.is_null() {
                let row = &*a;
                let mut ips = Vec::new();
                let mut dns = Vec::new();
                let mut gateways = Vec::new();
                let mut u = row.FirstUnicastAddress;
                while !u.is_null() {
                    if let Some(v) = address(&(*u).Address) {
                        ips.push(v);
                    }
                    u = (*u).Next;
                }
                let mut d = row.FirstDnsServerAddress;
                while !d.is_null() {
                    if let Some(v) = address(&(*d).Address) {
                        dns.push(v);
                    }
                    d = (*d).Next;
                }
                let mut g = row.FirstGatewayAddress;
                while !g.is_null() {
                    if let Some(v) = address(&(*g).Address) {
                        gateways.push(v);
                    }
                    g = (*g).Next;
                }
                result.insert(wide_ptr(row.FriendlyName), (ips, dns, gateways));
                a = row.Next;
            }
            return result;
        }
        result
    }
    unsafe fn wide_ptr(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while len < 1024 && *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(slice::from_raw_parts(p, len))
    }
    pub fn read() -> Result<Vec<Adapter>, String> {
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = ptr::null_mut();
            let status = GetIfTable2(&mut table);
            if status != 0 || table.is_null() {
                return Err(format!("GetIfTable2 failed ({status})"));
            }
            let mut best = 0u32;
            let route = if GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut best) == 0 {
                Some(best)
            } else {
                None
            };
            let config = CONFIG.with(|cell| {
                let mut cache = cell.borrow_mut();
                if cache
                    .as_ref()
                    .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(15))
                {
                    *cache = Some((Instant::now(), addresses()));
                }
                cache.as_ref().unwrap().1.clone()
            });
            let rows = slice::from_raw_parts(
                ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                (*table).NumEntries as usize,
            );
            let result = rows
                .iter()
                .map(|r| {
                    let name = wide(&r.Alias);
                    let (ips, dns, gateways) = config.get(&name).cloned().unwrap_or_default();
                    Adapter {
                        name,
                        index: r.InterfaceIndex,
                        received: r.InOctets,
                        sent: r.OutOctets,
                        kind: match r.Type {
                            6 => "Ethernet",
                            71 => "Wi-Fi",
                            23 => "PPP",
                            24 => "Loopback",
                            131 => "Tunnel",
                            _ => "Other",
                        }
                        .into(),
                        up: r.OperStatus == 1,
                        link_mbps: if r.ReceiveLinkSpeed > 0 {
                            Some(r.ReceiveLinkSpeed as f64 / 1e6)
                        } else {
                            None
                        },
                        addresses: ips,
                        dns,
                        gateways,
                        default_route: route == Some(r.InterfaceIndex),
                    }
                })
                .collect();
            FreeMibTable(table.cast());
            Ok(result)
        }
    }
}
#[cfg(windows)]
pub fn adapters() -> Result<Vec<Adapter>, String> {
    native::read()
}
#[cfg(not(windows))]
pub fn adapters() -> Result<Vec<Adapter>, String> {
    Err("Windows networking APIs are unavailable.".into())
}
