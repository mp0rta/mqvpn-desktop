use crate::model::{PerPath, StatsTick};
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathSample { pub ifname: String, pub rx_bytes: u64, pub tx_bytes: u64, pub srtt_ms: f64, pub active: bool }

/// The engine's cumulative counters at one instant.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample { pub rx_bytes: u64, pub tx_bytes: u64, pub dgram_sent: u64, pub dgram_lost: u64, pub paths: Vec<PathSample> }

const LOSS_WINDOW_MS: i64 = 5_000;

#[derive(Default)]
pub struct RateMeter {
    last: Option<(i64, Sample)>,
    /// `(now_ms, dgram_sent, dgram_lost)` of the samples in the loss window.
    window: VecDeque<(i64, u64, u64)>,
}

impl RateMeter {
    pub fn new() -> Self { Self::default() }
    pub fn reset(&mut self) { *self = Self::default(); }

    pub fn sample(&mut self, now_ms: i64, s: &Sample) -> Option<StatsTick> {
        self.window.push_back((now_ms, s.dgram_sent, s.dgram_lost));
        while self.window.front().is_some_and(|w| w.0 < now_ms - LOSS_WINDOW_MS) { self.window.pop_front(); }
        let (t0, p) = self.last.replace((now_ms, s.clone()))?;
        let dt = (now_ms - t0) as f64 / 1000.0;
        if dt <= 0.0 { return None; }
        // saturating: a counter that went backwards (engine restarted) counts as 0
        let mbps = |new: u64, old: u64| new.saturating_sub(old) as f64 * 8.0 / 1e6 / dt;
        let (dl, ul) = (mbps(s.rx_bytes, p.rx_bytes), mbps(s.tx_bytes, p.tx_bytes));

        // per path: byte deltas against the same interface's n-th path of the previous sample
        let deltas: Vec<(u64, u64)> = s.paths.iter().enumerate().map(|(i, c)| {
            let n = s.paths[..i].iter().filter(|x| x.ifname == c.ifname).count();
            let (r0, t0) = p.paths.iter().filter(|x| x.ifname == c.ifname).nth(n).map_or((0, 0), |x| (x.rx_bytes, x.tx_bytes));
            (c.rx_bytes.saturating_sub(r0), c.tx_bytes.saturating_sub(t0))
        }).collect();

        let mut ifs: Vec<(&str, u64, u64)> = vec![];
        for (c, &(r, t)) in s.paths.iter().zip(&deltas) {
            match ifs.iter_mut().find(|x| x.0 == c.ifname) {
                Some(x) => { x.1 += r; x.2 += t; }
                None => ifs.push((&c.ifname, r, t)),
            }
        }
        let (sum_r, sum_t) = ifs.iter().fold((0u64, 0u64), |(a, b), x| (a + x.1, b + x.2));
        let share = |total: f64, x: u64, sum: u64| if sum > 0 { total * x as f64 / sum as f64 } else { 0.0 };

        let w_sum: u64 = sum_r + sum_t;
        let latency_ms = if w_sum > 0 {
            Some(s.paths.iter().zip(&deltas).map(|(c, &(r, t))| c.srtt_ms * (r + t) as f64).sum::<f64>() / w_sum as f64)
        } else {
            s.paths.iter().filter(|c| c.active).map(|c| c.srtt_ms).min_by(f64::total_cmp)
        };

        let (_, os, ol) = *self.window.front()?;
        let loss_pct = (s.dgram_sent > os)
            .then(|| 100.0 * s.dgram_lost.saturating_sub(ol) as f64 / s.dgram_sent.saturating_sub(os) as f64);

        Some(StatsTick {
            epoch_ms: now_ms,
            dl_mbps: dl,
            ul_mbps: ul,
            per_path: ifs.iter().filter(|x| !x.0.is_empty()).map(|&(n, r, t)| PerPath {
                ifname: n.to_string(), dl_mbps: share(dl, r, sum_r), ul_mbps: share(ul, t, sum_t),
            }).collect(),
            total_rx_bytes: s.rx_bytes,
            total_tx_bytes: s.tx_bytes,
            latency_ms,
            loss_pct,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(rx: u64, tx: u64, paths: Vec<PathSample>) -> Sample { Sample { rx_bytes: rx, tx_bytes: tx, paths, ..Default::default() } }
    fn p(name: &str, rx: u64, tx: u64, srtt: f64, active: bool) -> PathSample {
        PathSample { ifname: name.into(), rx_bytes: rx, tx_bytes: tx, srtt_ms: srtt, active }
    }

    #[test] fn rates_use_the_measured_interval() {
        let mut r = RateMeter::new();
        assert!(r.sample(0, &s(0, 0, vec![])).is_none());
        let t = r.sample(1000, &s(2_500_000, 125_000, vec![])).unwrap();
        assert_eq!((t.dl_mbps, t.ul_mbps, t.total_rx_bytes), (20.0, 1.0, 2_500_000));
        let t = r.sample(1250, &s(2_500_000 + 625_000, 125_000, vec![])).unwrap(); // 250 ms later
        assert_eq!(t.dl_mbps, 20.0);
        assert_eq!(r.sample(2000, &s(0, 0, vec![])).unwrap().dl_mbps, 0.0); // counters went back
    }
    #[test] fn per_path_splits_the_total_by_byte_share() {
        let mut r = RateMeter::new();
        r.sample(0, &s(0, 0, vec![p("a", 0, 0, 10.0, true), p("b", 0, 0, 30.0, true)]));
        let t = r.sample(1000, &s(0, 125_000, vec![p("a", 0, 375_000, 10.0, true), p("b", 0, 125_000, 30.0, true)])).unwrap();
        assert_eq!((t.per_path[0].ul_mbps, t.per_path[1].ul_mbps), (0.75, 0.25));
        assert_eq!(t.latency_ms, Some(15.0)); // 10*0.75 + 30*0.25
    }
    #[test] fn paths_on_one_interface_are_summed_in_first_seen_order() {
        let mut r = RateMeter::new();
        r.sample(0, &s(0, 0, vec![p("b", 0, 0, 1.0, true), p("a", 0, 0, 1.0, true), p("b", 0, 0, 1.0, true)]));
        let t = r.sample(1000, &s(0, 125_000, vec![p("b", 0, 25_000, 1.0, true), p("a", 0, 50_000, 1.0, true), p("b", 0, 50_000, 1.0, true)])).unwrap();
        assert_eq!(t.per_path.iter().map(|x| (x.ifname.as_str(), x.ul_mbps)).collect::<Vec<_>>(), [("b", 0.6), ("a", 0.4)]);
    }
    #[test] fn latency_falls_back_to_the_lowest_active_srtt() {
        let mut r = RateMeter::new();
        let idle = s(0, 0, vec![p("a", 0, 0, 12.0, true), p("b", 0, 0, 3.0, false)]);
        r.sample(0, &idle);
        assert_eq!(r.sample(500, &idle).unwrap().latency_ms, Some(12.0));
        assert_eq!(r.sample(1000, &s(0, 0, vec![])).unwrap().latency_ms, None);
    }
    #[test] fn unnamed_path_counts_for_latency_but_has_no_row() {
        let mut r = RateMeter::new();
        r.sample(0, &s(0, 0, vec![p("", 0, 0, 7.0, true)]));
        let t = r.sample(1000, &s(0, 125_000, vec![p("", 0, 125_000, 7.0, true)])).unwrap();
        assert_eq!((t.latency_ms, t.per_path.len(), t.ul_mbps), (Some(7.0), 0, 1.0));
    }
    #[test] fn loss_is_over_the_last_five_seconds() {
        let mut r = RateMeter::new();
        let d = |sent, lost| Sample { dgram_sent: sent, dgram_lost: lost, ..Default::default() };
        r.sample(0, &d(0, 0));
        assert_eq!(r.sample(1000, &d(100, 5)).unwrap().loss_pct, Some(5.0));
        assert_eq!(r.sample(7000, &d(100, 5)).unwrap().loss_pct, None);  // nothing sent in the window
    }
}
