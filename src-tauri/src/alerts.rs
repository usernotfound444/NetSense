use super::{Point, Settings};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Alerts {
    weak: u32,
    high: u32,
    missing: u32,
    no_route: u32,
    restored: u32,
    outage: bool,
    last: HashMap<&'static str, Instant>,
}
impl Alerts {
    pub fn evaluate(
        &mut self,
        p: &Point,
        s: &Settings,
        bytes: u64,
        quiet: bool,
        t: Instant,
    ) -> Vec<String> {
        self.high = if p.latency.is_some_and(|v| v > s.threshold) {
            self.high.saturating_add(1)
        } else {
            0
        };
        self.missing = if p.probe_attempted && p.latency.is_none() {
            self.missing.saturating_add(1)
        } else {
            0
        };
        self.no_route =
            if p.adapter.is_empty() && p.status != "Windows interface information unavailable" {
                self.no_route.saturating_add(1)
            } else {
                0
            };
        self.restored = if !p.adapter.is_empty() {
            self.restored.saturating_add(1)
        } else {
            0
        };
        self.weak = if p.wifi_signal.is_some_and(|v| v < 30) {
            self.weak.saturating_add(1)
        } else {
            0
        };
        let mut candidates = Vec::new();
        if self.weak >= 3 {
            candidates.push(("wifi", "Windows reports weak Wi-Fi signal quality.".into()));
        }
        if self.high >= 3 {
            candidates.push((
                "high",
                format!(
                    "Diagnostic latency is {:.0} ms.",
                    p.latency.unwrap_or_default()
                ),
            ));
        }
        if self.missing >= 3 {
            candidates.push(("probe","The diagnostic endpoint timed out three or more times. Other internet services may still work.".into()));
        }
        if self.no_route >= 3 && !self.outage {
            self.outage = true;
            candidates.push((
                "outage",
                "The selected network route is unavailable.".into(),
            ));
        }
        if self.restored >= 3 && self.outage {
            self.outage = false;
            candidates.push((
                "recovered",
                "The selected network route is available again.".into(),
            ));
        }
        if s.data_limit_mb
            .is_some_and(|limit| bytes >= limit.saturating_mul(1_000_000))
        {
            candidates.push(("data", "The session data threshold was reached.".into()));
        }
        let mut messages = Vec::new();
        for (key, message) in candidates {
            if self.last.get(key).is_none_or(|prev| {
                t.duration_since(*prev) >= Duration::from_secs(s.cooldown_seconds.clamp(60, 3600))
            }) {
                self.last.insert(key, t);
                if !quiet {
                    messages.push(message);
                }
            }
        }
        messages
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cooldown_and_recovery() {
        let mut a = Alerts::default();
        let s = Settings::defaults();
        let t = Instant::now();
        let p = Point::default();
        assert!(a.evaluate(&p, &s, 0, false, t).is_empty());
        assert!(a.evaluate(&p, &s, 0, false, t).is_empty());
        assert_eq!(a.evaluate(&p, &s, 0, false, t).len(), 1);
        assert!(a.evaluate(&p, &s, 0, false, t).is_empty());
        let p = Point {
            adapter: "Wi-Fi".into(),
            ..Default::default()
        };
        a.evaluate(&p, &s, 0, false, t);
        a.evaluate(&p, &s, 0, false, t);
        assert_eq!(a.evaluate(&p, &s, 0, false, t).len(), 1);
    }
}
