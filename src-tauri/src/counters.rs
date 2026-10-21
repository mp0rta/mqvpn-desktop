use crate::model::{PerPath, StatsTick};
use std::collections::HashMap;

type Counters = HashMap<String, (u64, u64)>;

/// `iface -> (rx_bytes, tx_bytes)`; lines without `name:` + numeric fields (headers) are skipped.
pub fn parse_proc_net_dev(s: &str) -> Counters {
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
    last: Option<(i64, Counters)>,
}

impl RateMeter {
    pub fn new(tun: &str) -> Self { Self { tun: tun.into(), last: None } }
    pub fn reset(&mut self) { self.last = None; }

    pub fn sample(&mut self, now_ms: i64, c: &Counters, members: &[String]) -> Option<StatsTick> {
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
        let (dl, ul) = (mbps(tr, pr), mbps(tt, pt));
        // NIC counters also carry QUIC overhead and ACKs the tunnel never sees, so they only
        // decide each path's share of the tunnel total; the lines then always sum to it.
        let nic: Vec<(f64, f64)> = members.iter().map(|m| {
            let ((r, t), (r0, t0)) = (cur(m), prev(m));
            (mbps(r, r0), mbps(t, t0))
        }).collect();
        let (sum_r, sum_t) = nic.iter().fold((0.0, 0.0), |(a, b), (r, t)| (a + r, b + t));
        let share = |total: f64, x: f64, sum: f64| if sum > 0.0 { total * x / sum } else { 0.0 };
        Some(StatsTick {
            epoch_ms: now_ms,
            dl_mbps: dl,
            ul_mbps: ul,
            per_path: members.iter().zip(&nic).map(|(m, &(r, t))| PerPath {
                ifname: m.clone(), dl_mbps: share(dl, r, sum_r), ul_mbps: share(ul, t, sum_t),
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
        // the only path that moved bytes carries the whole tunnel total
        assert_eq!(t.per_path[0].dl_mbps, 20.0);
        assert_eq!(t.per_path[1].dl_mbps, 0.0);
        assert_eq!(t.latency_ms, None);
        // counter reset -> 0, no underflow
        let t = r.sample(1000, &c(0, 0), &["enp4s0".into()]).unwrap();
        assert_eq!(t.dl_mbps, 0.0);
    }
    #[test] fn per_path_splits_the_tunnel_total_by_nic_share() {
        // during a download the NICs send ACKs the tunnel never sees: a path must not exceed the total
        let mut r = RateMeter::new("mqvpn0");
        let c = |tun_tx: u64, a_tx: u64, b_tx: u64| HashMap::from([
            ("mqvpn0".to_string(), (0, tun_tx)), ("a".to_string(), (0, a_tx)), ("b".to_string(), (0, b_tx)),
        ]);
        let m = ["a".to_string(), "b".to_string()];
        r.sample(0, &c(0, 0, 0), &m);
        let t = r.sample(1000, &c(125_000, 375_000, 125_000), &m).unwrap(); // tun 1 Mbps; nics 3 + 1 Mbps
        assert_eq!(t.ul_mbps, 1.0);
        assert_eq!((t.per_path[0].ul_mbps, t.per_path[1].ul_mbps), (0.75, 0.25));
        // tunnel moved bytes but no NIC did: nothing to attribute
        let t = r.sample(2000, &c(250_000, 375_000, 125_000), &m).unwrap();
        assert_eq!((t.ul_mbps, t.per_path[0].ul_mbps, t.per_path[1].ul_mbps), (1.0, 0.0, 0.0));
    }
}
