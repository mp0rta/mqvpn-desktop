#![allow(dead_code)]
use crate::model::{PerPath, StatsTick};
use std::collections::HashMap;

/// `iface -> (rx_bytes, tx_bytes)`; lines without `name:` + numeric fields (headers) are skipped.
pub fn parse_proc_net_dev(s: &str) -> HashMap<String, (u64, u64)> {
    s.lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(':')?;
            let f: Vec<u64> = rest.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
            Some((name.trim().to_string(), (*f.first()?, *f.get(8)?)))
        })
        .collect()
}

pub struct RateMeter {
    tun: String,
    last: Option<(i64, HashMap<String, (u64, u64)>)>,
}

impl RateMeter {
    pub fn new(tun: &str) -> Self { Self { tun: tun.into(), last: None } }
    pub fn reset(&mut self) { self.last = None; }

    pub fn sample(&mut self, now_ms: i64, c: &HashMap<String, (u64, u64)>, members: &[String]) -> Option<StatsTick> {
        let cur = |k: &str| c.get(k).copied().unwrap_or((0, 0));
        let prev = self.last.replace((now_ms, c.clone()));
        let (t0, p) = prev?;
        let dt = (now_ms - t0) as f64 / 1000.0;
        if dt <= 0.0 { return None; }
        let prev = |k: &str| p.get(k).copied().unwrap_or((0, 0));
        // saturating: a counter that went backwards (interface re-created) counts as 0
        let mbps = |new: u64, old: u64| new.saturating_sub(old) as f64 * 8.0 / 1e6 / dt;
        let (tr, tt) = cur(&self.tun);
        let (pr, pt) = prev(&self.tun);
        Some(StatsTick {
            epoch_ms: now_ms,
            dl_mbps: mbps(tr, pr),
            ul_mbps: mbps(tt, pt),
            per_path: members.iter().map(|m| {
                let (r, t) = cur(m);
                let (r0, t0) = prev(m);
                PerPath { ifname: m.clone(), dl_mbps: mbps(r, r0), ul_mbps: mbps(t, t0) }
            }).collect(),
            total_rx_bytes: tr,
            total_tx_bytes: tt,
            latency_ms: None,
            loss_pct: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    #[test] fn parses_proc_net_dev() {
        let s = "Inter-|   Receive |  Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets\n\
  enp4s0: 1000 10 0 0 0 0 0 0 2000 20 0 0 0 0 0 0\n    lo: 5 1 0 0 0 0 0 0 5 1 0 0 0 0 0 0\n";
        let m = parse_proc_net_dev(s);
        assert_eq!(m["enp4s0"], (1000, 2000));
        assert_eq!(m["lo"], (5, 5));
        assert_eq!(parse_proc_net_dev("enp4s0:1000 10 0 0 0 0 0 0 2000 20\n")["enp4s0"], (1000, 2000));
    }
    #[test] fn rate_meter_math() {
        let mut r = RateMeter::new("mqvpn0");
        let c = |t: u64, a: u64| HashMap::from([("mqvpn0".to_string(), (t, t / 10)), ("enp4s0".to_string(), (a, 0))]);
        assert!(r.sample(0, &c(0, 0), &["enp4s0".into()]).is_none());
        let t = r.sample(500, &c(1_250_000, 625_000), &["enp4s0".into(), "enp5s0".into()]).unwrap();
        assert_eq!(t.dl_mbps, 20.0);
        assert_eq!(t.total_rx_bytes, 1_250_000);
        assert_eq!(t.per_path[0].dl_mbps, 10.0);
        assert_eq!(t.per_path[1].dl_mbps, 0.0);
        assert_eq!(t.latency_ms, None);
        // counter reset -> 0, no underflow
        let t = r.sample(1000, &c(0, 0), &["enp4s0".into()]).unwrap();
        assert_eq!(t.dl_mbps, 0.0);
    }
}
