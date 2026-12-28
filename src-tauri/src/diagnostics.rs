use super::{Point, Settings};
use serde::Serialize;
use std::time::Instant;

pub fn rates(
    previous: Option<(u64, u64, Instant)>,
    rx: u64,
    tx: u64,
    now: Instant,
) -> Option<(u64, u64, f64, f64)> {
    let (old_rx, old_tx, then) = previous?;
    let elapsed = now.checked_duration_since(then)?.as_secs_f64();
    if elapsed <= 0.0 || elapsed >= 60.0 {
        return None;
    }
    let down = rx.checked_sub(old_rx)?;
    let up = tx.checked_sub(old_tx)?;
    Some((
        down,
        up,
        down as f64 * 8.0 / elapsed / 1e6,
        up as f64 * 8.0 / elapsed / 1e6,
    ))
}
pub fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((p.clamp(0.0, 1.0) * sorted.len() as f64).ceil() as usize).max(1);
    Some(sorted[rank - 1])
}
#[derive(Serialize, Default)]
pub struct Statistics {
    pub attempts: usize,
    pub successes: usize,
    pub timeout_percent: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
    pub median: Option<f64>,
    pub p95: Option<f64>,
    pub jitter: Option<f64>,
    pub peak_down: Option<f64>,
    pub peak_up: Option<f64>,
}
pub fn statistics(points: &[Point], target: &str) -> Statistics {
    let samples: Vec<&Point> = points
        .iter()
        .filter(|p| p.probe_attempted && p.target == target)
        .collect();
    let values: Vec<f64> = samples.iter().filter_map(|p| p.latency).collect();
    let jitter: Vec<f64> = samples
        .windows(2)
        .filter_map(|w| Some((w[1].latency? - w[0].latency?).abs()))
        .collect();
    let mean = |a: &[f64]| {
        if a.is_empty() {
            None
        } else {
            Some(a.iter().sum::<f64>() / a.len() as f64)
        }
    };
    Statistics {
        attempts: samples.len(),
        successes: values.len(),
        timeout_percent: if samples.is_empty() {
            None
        } else {
            Some((samples.len() - values.len()) as f64 * 100.0 / samples.len() as f64)
        },
        min: percentile(&values, 0.0),
        max: percentile(&values, 1.0),
        mean: mean(&values),
        median: percentile(&values, 0.5),
        p95: percentile(&values, 0.95),
        jitter: mean(&jitter),
        peak_down: points.iter().filter_map(|p| p.down).max_by(f64::total_cmp),
        peak_up: points.iter().filter_map(|p| p.up).max_by(f64::total_cmp),
    }
}
#[derive(Serialize)]
pub struct Finding {
    pub symptom: String,
    pub evidence: String,
    pub possibility: String,
    pub action: String,
    pub limitation: String,
    pub confidence: String,
}
pub fn findings(points: &[Point], s: &Settings, events: &[(u64, String)]) -> Vec<Finding> {
    let Some(newest) = points.last() else {
        return vec![];
    };
    let Some(last) = points.iter().rev().find(|p| {
        p.target == s.target
            && newest.time.saturating_sub(p.time) <= 60_000
            && p.latency.is_some_and(|v| v > s.threshold)
    }) else {
        return vec![];
    };
    let Some(latency) = last.latency else {
        return vec![];
    };
    if latency <= s.threshold || last.target != s.target {
        return vec![];
    }
    let previous: Vec<&Point> = points
        .iter()
        .rev()
        .filter(|p| p.time < last.time)
        .take(30)
        .filter(|p| p.target == s.target)
        .collect();
    let baseline = percentile(
        &previous
            .iter()
            .filter_map(|p| p.latency)
            .collect::<Vec<_>>(),
        0.5,
    );
    let mut evidence = format!("Endpoint {latency:.0} ms · threshold {:.0} ms", s.threshold);
    if let Some(b) = baseline {
        evidence.push_str(&format!(" · recent median {b:.0} ms"));
    }
    if let Some(g) = last.gateway_latency {
        evidence.push_str(&format!(" · gateway {g:.0} ms"));
    }
    if let Some(u) = last.up {
        evidence.push_str(&format!(" · upload {u:.2} Mbps"));
    }
    if let Some(d) = last.down {
        evidence.push_str(&format!(" · download {d:.2} Mbps"));
    }
    evidence.push_str(&format!(
        " · observed {} seconds ago",
        newest.time.saturating_sub(last.time) / 1000
    ));
    if let Some(signal) = last.wifi_signal {
        evidence.push_str(&format!(" · Wi-Fi signal {signal}%"));
    }
    if let Some((_, event)) = events
        .iter()
        .rev()
        .find(|(t, e)| t.abs_diff(last.time) <= 10_000 && !e.starts_with("Latency exceeded"))
    {
        evidence.push_str(&format!(" · nearby event {event}"));
    }
    let gateway_base = percentile(
        &previous
            .iter()
            .filter_map(|p| p.gateway_latency)
            .collect::<Vec<_>>(),
        0.5,
    );
    let (possibility, action) = if last
        .wifi_signal
        .zip(previous.iter().find_map(|p| p.wifi_signal))
        .is_some_and(|(current, prior)| prior >= current.saturating_add(15))
    {
        (
            "Local wireless signal instability",
            "Compare signal quality near the router and on Ethernet.",
        )
    } else if last
        .gateway_latency
        .zip(gateway_base)
        .is_some_and(|(g, b)| g > b + 15.0)
    {
        (
            "Local link or gateway instability",
            "Compare Ethernet and Wi-Fi, and check hotspot or router stability.",
        )
    } else if last.up.is_some_and(|u| u > 5.0) {
        (
            "Upload congestion or queueing",
            "Pause large uploads and repeat the observation.",
        )
    } else if last.down.is_some_and(|d| d > 20.0) {
        (
            "Download congestion or queueing",
            "Pause large downloads and repeat the observation.",
        )
    } else {
        (
            "Upstream congestion or endpoint delay",
            "Compare another authorized endpoint and check the connection timeline.",
        )
    };
    let confidence = if previous.len() >= 3
        && last
            .gateway_latency
            .zip(gateway_base)
            .is_some_and(|(g, b)| g > b + 15.0)
    {
        "Moderate"
    } else {
        "Low"
    };
    vec![Finding {symptom:"Recent high diagnostic endpoint latency".into(),evidence,
        possibility:possibility.into(),action:action.into(),confidence:confidence.into(),
        limitation:"These measurements show correlation. A single endpoint cannot establish the cause or in-game latency.".into()}]
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn counter_reset_and_sleep_are_unavailable() {
        let t = Instant::now();
        assert!(rates(Some((100, 100, t)), 99, 200, t + Duration::from_secs(1)).is_none());
        assert!(rates(Some((100, 100, t)), 200, 200, t + Duration::from_secs(61)).is_none());
        assert_eq!(
            rates(Some((0, 0, t)), 1_000_000, 0, t + Duration::from_secs(1))
                .unwrap()
                .2,
            8.0
        );
    }
    #[test]
    fn percentiles_and_missing_samples() {
        assert_eq!(percentile(&[4.0, 1.0, 3.0, 2.0], 0.95), Some(4.0));
        assert_eq!(percentile(&[], 0.5), None);
        let p = |latency| Point {
            target: "a".into(),
            probe_attempted: true,
            latency,
            ..Default::default()
        };
        let stats = statistics(&[p(Some(10.0)), p(None), p(Some(20.0))], "a");
        assert_eq!(stats.jitter, None);
        assert_eq!(stats.successes, 2);
        assert!((stats.timeout_percent.unwrap() - 100.0 / 3.0).abs() < 0.001);
    }
    #[test]
    fn finding_has_evidence() {
        let p = Point {
            target: "a".into(),
            latency: Some(200.0),
            up: Some(8.0),
            ..Default::default()
        };
        let s = Settings {
            target: "a".into(),
            ..Settings::defaults()
        };
        assert_eq!(
            findings(&[p], &s, &[])[0].possibility,
            "Upload congestion or queueing"
        );
    }
    #[test]
    fn recent_spike_keeps_nearby_event_after_recovery() {
        let settings = Settings {
            target: "a".into(),
            ..Settings::defaults()
        };
        let points = [
            Point {
                time: 10_000,
                target: "a".into(),
                latency: Some(250.0),
                ..Default::default()
            },
            Point {
                time: 15_000,
                target: "a".into(),
                latency: Some(20.0),
                ..Default::default()
            },
        ];
        let findings = findings(&points, &settings, &[(9_000, "Incoming call".into())]);
        assert!(findings[0].evidence.contains("Incoming call"));
        assert!(findings[0].evidence.contains("5 seconds ago"));
    }
}
