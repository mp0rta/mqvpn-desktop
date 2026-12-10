// The only module besides `cmp` that knows CMP member names (mqvpn `docs/client-mgmt-api.md`): it turns
// replies and event records into the terms `Core` takes. No sockets, never calls `Core`.

use crate::core::{EngineState, EngineView, Link, Record, SchedulerView};
use crate::counters::{PathSample, Sample};
use crate::model::{ApiError, EngineMessage, ErrorCode, MsgLevel, Negotiated, Negotiation, PathStatus, ReorderStats};
use serde_json::{json, Value};

pub fn hello_params() -> Value {
    json!({"client_name": "mqvpn-desktop", "client_version": env!("CARGO_PKG_VERSION"), "cmp_versions": ["1.0"]})
}

/// Err(ServiceUnavailable, detail) when `instance_id` is missing or capability `session` is absent.
pub fn link(hello_result: &Value) -> Result<Link, ApiError> {
    let missing = |what: &str| ApiError::new(ErrorCode::ServiceUnavailable, Some(format!("the service did not report {what}")));
    let instance = hello_result["instance_id"].as_str().ok_or_else(|| missing("instance_id"))?;
    if !hello_result["capabilities"].as_array().is_some_and(|c| c.iter().any(|x| x == "session")) {
        return Err(missing("the session capability"));
    }
    Ok(Link { version: hello_result["endpoint_version"].as_str().unwrap_or("").into(), instance: instance.into() })
}

pub fn view(status_result: &Value) -> Option<EngineView> {
    let s = &status_result["session"];
    let state = match s["state"].as_str()? {
        "closed" | "starting" => EngineState::Closed,
        "connecting" => EngineState::Connecting,
        "authenticating" => EngineState::Authenticating,
        "tunnel_ready" => EngineState::TunnelReady,
        "connected" => EngineState::Connected,
        "reconnecting" => EngineState::Reconnecting,
        _ => return None,
    };
    let generation = s["generation"].as_u64()?;
    let ts = |v: &Value| v.as_str().and_then(parse_ts);

    let mut paths: Vec<(String, PathStatus)> = vec![];
    let mut path_samples = vec![];
    for p in status_result["paths"].as_array().map_or(&[][..], |a| a) {
        // "" = bound to no interface (a session another program started without `paths`)
        let ifname = p["interface"].as_str().unwrap_or("");
        let st = match p["state"].as_str() {
            Some("adding") => PathStatus::Pending,
            Some("active") => PathStatus::Active,
            Some("standby") => PathStatus::Standby,
            Some("degraded") => PathStatus::Degraded,
            Some("closed") => PathStatus::Closed,
            _ => continue,
        };
        path_samples.push(PathSample {
            ifname: ifname.into(),
            rx_bytes: p["rx_bytes"].as_u64().unwrap_or(0),
            tx_bytes: p["tx_bytes"].as_u64().unwrap_or(0),
            srtt_ms: p["srtt_ms"].as_f64().unwrap_or(0.0),
            active: st == PathStatus::Active,
        });
        if ifname.is_empty() { continue; } // sampled for latency above; no row to show it on
        // a stale closed slot must not hide the live path on the same interface
        match paths.iter_mut().find(|x| x.0 == ifname) {
            Some(x) if x.1 == PathStatus::Closed => x.1 = st,
            Some(_) => {}
            None => paths.push((ifname.into(), st)),
        }
    }

    let t = &status_result["traffic"];
    let n = |k: &str| t[k].as_u64().unwrap_or(0);
    let sched = &status_result["multipath"]["scheduler"];
    // absent before engine 0.23.0, null outside tunnel_ready/connected: both unknown
    let neg = |k: &str| match status_result["negotiated"][k].as_str() {
        Some("on") => Some(Negotiation::On),
        Some("refused") => Some(Negotiation::Refused),
        Some("off") => Some(Negotiation::Off),
        _ => None,
    };
    Some(EngineView {
        generation,
        state,
        connected_at_ms: ts(&s["connected_at"]),
        next_retry_at_ms: ts(&s["next_retry_at"]),
        last_error: session_error(&s["last_error"]),
        paths,
        scheduler: SchedulerView {
            requested: sched["requested"].as_str().unwrap_or("").into(),
            applied: sched["applied"].as_str().map(Into::into),
        },
        negotiated: Negotiated { reorder: neg("reorder"), hybrid: neg("hybrid") },
        redundant_paused: status_result["multipath"]["redundant_paused"] == true,
        sample: Sample { rx_bytes: n("rx_bytes"), tx_bytes: n("tx_bytes"), dgram_sent: n("dgram_sent"), dgram_lost: n("dgram_lost"), paths: path_samples },
        idle: s["state"] == "closed",
    })
}

/// `record` is None when `session_generation` is missing: the cursor still moves past it.
pub struct Event { pub sequence: u64, pub record: Option<(u64, Record)> }

/// None only when `sequence` is missing.
pub fn event(record: &Value, live: bool) -> Option<Event> {
    let sequence = record["sequence"].as_u64()?;
    let record = record["session_generation"].as_u64().map(|g| (g, record_of(record, live)));
    Some(Event { sequence, record })
}

fn record_of(r: &Value, live: bool) -> Record {
    let ty = r["type"].as_str().unwrap_or("");
    let level = match r["severity"].as_str() {
        Some("warning") => Some(MsgLevel::Warn),
        Some("error") => Some(MsgLevel::Error),
        _ if ty == "multipath.redundant_paused" || ty == "multipath.redundant_resumed" => Some(MsgLevel::Info),
        _ => None,
    };
    let last_error = &r["data"]["last_error"];
    let message = level.map(|level| {
        let mut text = r["message"].as_str().unwrap_or("").to_string();
        if let Some(m) = last_error["message"].as_str() { text = format!("{text}: {m}"); }
        EngineMessage {
            epoch_ms: r["timestamp"].as_str().and_then(parse_ts).unwrap_or(0),
            level,
            text,
            notify: live && !["session.", "path.", "multipath."].iter().any(|p| ty.starts_with(p)),
        }
    });
    let failure = live && (ty == "session.closed" || ty == "session.reconnecting") && !last_error.is_null();
    Record { message, failure }
}

pub fn listed(list_result: &Value, live: bool) -> Vec<Event> {
    list_result["events"].as_array().map_or(vec![], |a| a.iter().filter_map(|r| event(r, live)).collect())
}

pub fn notified(notify_params: &Value, live: bool) -> Option<Event> { event(&notify_params["event"], live) }

pub fn list_params(since: u64) -> Value { json!({"since": since, "limit": 100}) }
pub fn subscribe_params(since: u64) -> Value { json!({"since": since}) }
pub fn connect_params(config: Value) -> Value { json!({"config": config}) }

pub fn session_error(last_error: &Value) -> Option<ApiError> {
    let o = last_error.as_object()?;
    let code = match o.get("code").and_then(Value::as_i64) {
        Some(1005 | 1012 | 1004) => ErrorCode::Unreachable,
        Some(1006) => ErrorCode::TlsFailed,
        Some(1007) => ErrorCode::AuthFailed,
        Some(1013) => ErrorCode::Protocol,
        _ => ErrorCode::Engine,
    };
    Some(ApiError::new(code, o.get("message").and_then(Value::as_str).map(Into::into)))
}

/// For the `session.connect` reply: 1015 (already connecting) is not an error to show.
pub fn rpc_error(e: &crate::cmp::RpcError) -> Option<ApiError> {
    let code = match e.code {
        1015 => return None,
        1002 => ErrorCode::InvalidSettings,
        _ => ErrorCode::Engine,
    };
    Some(ApiError::new(code, Some(e.message.clone())))
}

pub fn reorder_stats(result: &Value, now_ms: i64) -> ReorderStats {
    let n = |k: &str| result[k].as_u64().unwrap_or(0);
    ReorderStats {
        epoch_ms: now_ms,
        delivered: n("delivered"),
        gap: n("gap"),
        gap_filled: n("gap_filled"),
        gap_timeout: n("gap_timeout"),
        residence_buckets: result["residence_buckets"].as_array().filter(|a| a.len() == 12)
            .and_then(|a| a.iter().map(Value::as_u64).collect()),
    }
}

pub fn generation_of(connect_result: &Value) -> Option<u64> { connect_result["session_generation"].as_u64() }

/// `YYYY-MM-DDTHH:MM:SS[.fff]Z` to epoch ms.
pub fn parse_ts(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let num = |a: usize, z: usize| -> Option<i64> {
        let d = b.get(a..z)?;
        if !d.iter().all(u8::is_ascii_digit) { return None; }
        std::str::from_utf8(d).ok()?.parse().ok()
    };
    if b.len() < 20 || [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')].iter().any(|&(i, c)| b[i] != c) { return None; }
    let (y, m, d, hh, mm, ss) = (num(0, 4)?, num(5, 7)?, num(8, 10)?, num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let (ms, end) = if b[19] == b'.' {
        let end = 20 + b[20..].iter().take_while(|c| c.is_ascii_digit()).count();
        if end == 20 { return None; }
        (format!("{:0<3}", &s[20..end.min(23)]).parse::<i64>().ok()?, end)
    } else { (0, 19) };
    if &s[end..] != "Z" || !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 { return None; }
    // days from civil (Hinnant); March-based year
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(((days * 24 + hh) * 60 + mm) * 60_000 + ss * 1000 + ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS_CONNECTED: &str = r#"{
      "schema_version": "1.0", "timestamp": "2026-12-04T15:39:58.515Z",
      "client_process": {"version": "0.21.0", "pid": 4242, "uptime_seconds": 3, "state": "running", "instance_id": "A"},
      "session": {"state": "connected", "health": "healthy", "generation": 3, "connected_at": "2026-12-04T15:39:55.500Z",
        "uptime_seconds": 3, "reconnect_count": 0, "next_retry_at": null, "last_error": null},
      "traffic": {"rx_bytes": 1680, "tx_bytes": 9946, "dgram_sent": 20, "dgram_recv": 20, "dgram_lost": 0, "dgram_acked": 20},
      "multipath": {"scheduler": {"requested": "wlb", "applied": "minrtt"}, "congestion_control": "bbr2",
        "configured_path_count": 2, "active_path_count": 2, "standby_path_count": 0, "redundant_paused": null},
      "negotiated": {"reorder": "refused", "hybrid": "on"},
      "paths": [
        {"handle": 1, "path_id": 0, "interface": "eth0", "state": "active", "srtt_ms": 1.452, "rx_bytes": 2498, "tx_bytes": 1018, "last_error": null},
        {"handle": 2, "path_id": 1, "interface": "wlan0", "state": "active", "srtt_ms": 0.232, "rx_bytes": 118, "tx_bytes": 1652, "last_error": null}
      ]
    }"#;

    const STATUS_CLOSED: &str = r#"{
      "schema_version": "1.0", "timestamp": "2026-12-04T15:39:58.515Z",
      "session": {"state": "closed", "generation": 3, "connected_at": null, "next_retry_at": null,
        "last_error": {"code": 1005, "message": "could not resolve the server address"}},
      "traffic": null,
      "multipath": {"scheduler": {"requested": "wlb", "applied": null}, "redundant_paused": null},
      "paths": []
    }"#;

    const EVENTS_LIST: &str = r#"{"events": [
      {"sequence": 6, "timestamp": "2026-12-04T15:39:55.312Z", "severity": "info", "type": "session.authenticating",
       "message": "Session state changed to authenticating", "session_generation": 3,
       "data": {"state": "authenticating", "previous_state": "connecting"}},
      {"sequence": 7, "timestamp": "2026-12-04T15:39:55.468Z", "severity": "info", "type": "path.active",
       "message": "Path state changed to active", "session_generation": 3,
       "data": {"handle": 1, "interface": "eth0", "state": "active"}}
    ], "oldest_sequence": 1, "latest_sequence": 11}"#;

    const NOTIFY: &str = r#"{"stream_id": 1, "event": {"sequence": 12, "timestamp": "2026-12-04T15:39:56.031Z",
      "severity": "info", "type": "path.active", "message": "Path state changed to active", "session_generation": 3,
      "data": {"handle": 2, "interface": "wlan0", "state": "active"}}}"#;

    fn j(s: &str) -> Value { serde_json::from_str(s).unwrap() }

    fn status_with(f: impl FnOnce(&mut Value)) -> Value { let mut v = j(STATUS_CONNECTED); f(&mut v); v }

    fn ev(severity: &str, ty: &str, message: &str, data: Value) -> Value {
        json!({"sequence": 1, "timestamp": "2026-12-04T15:39:55.312Z", "severity": severity, "type": ty,
               "message": message, "session_generation": 3, "data": data})
    }

    #[test]
    fn parses_timestamps() {
        assert_eq!(parse_ts("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_ts("2026-12-04T15:39:58.515Z"), Some(1_796_398_798_515));
        assert_eq!(parse_ts("2024-02-29T00:00:00Z"), Some(1_709_164_800_000));
        assert_eq!(parse_ts("yesterday"), None);
    }

    #[test]
    fn connected_status_maps_every_field() {
        let v = view(&j(STATUS_CONNECTED)).unwrap();
        assert_eq!(v.generation, 3);
        assert_eq!(v.state, EngineState::Connected);
        assert_eq!(v.connected_at_ms, parse_ts("2026-12-04T15:39:55.500Z"));
        assert_eq!(v.paths, vec![("eth0".to_string(), PathStatus::Active), ("wlan0".to_string(), PathStatus::Active)]);
        assert_eq!((v.scheduler.requested.as_str(), v.scheduler.applied.as_deref()), ("wlb", Some("minrtt")));
        assert!(!v.redundant_paused);
        assert_eq!(v.negotiated, Negotiated { reorder: Some(Negotiation::Refused), hybrid: Some(Negotiation::On) });
        // an older service has no such member, and it is null while not connected
        let mut old = j(STATUS_CONNECTED);
        old.as_object_mut().unwrap().remove("negotiated");
        assert_eq!(view(&old).unwrap().negotiated, Negotiated::default());
        old["negotiated"] = json!({"reorder": null, "hybrid": null});
        assert_eq!(view(&old).unwrap().negotiated, Negotiated::default());
        assert_eq!(v.sample.rx_bytes, 1680);
        assert_eq!(v.sample.dgram_sent, 20);
        assert_eq!(v.sample.paths[1], PathSample { ifname: "wlan0".into(), rx_bytes: 118, tx_bytes: 1652, srtt_ms: 0.232, active: true });
    }

    #[test]
    fn closed_status_has_no_traffic() {
        let v = view(&j(STATUS_CLOSED)).unwrap();
        assert_eq!(v.state, EngineState::Closed);
        assert_eq!(v.sample, Sample::default());
        let e = v.last_error.unwrap();
        assert_eq!(e.code, ErrorCode::Unreachable);
        assert_eq!(e.detail.as_deref(), Some("could not resolve the server address"));
    }

    #[test]
    fn unknown_state_is_rejected() {
        assert!(view(&status_with(|v| v["session"]["state"] = json!("hibernating"))).is_none());
        assert!(view(&status_with(|v| { v.as_object_mut().unwrap().remove("session"); })).is_none());
        assert!(view(&status_with(|v| { v["session"].as_object_mut().unwrap().remove("generation"); })).is_none());
    }

    #[test]
    fn unnamed_path_is_sampled_but_not_listed() {
        let v = view(&status_with(|v| v["paths"] = json!([
            {"interface": "", "state": "active"},
            {"interface": "x0", "state": "weird"},
            {"interface": "eth0", "state": "closed"},
            {"interface": "eth0", "state": "active"},
            {"interface": "wlan0", "state": "adding"},
        ]))).unwrap();
        assert_eq!(v.paths, vec![("eth0".to_string(), PathStatus::Active), ("wlan0".to_string(), PathStatus::Pending)]);
        assert_eq!(v.sample.paths.iter().map(|p| (p.ifname.as_str(), p.active)).collect::<Vec<_>>(),
            [("", true), ("eth0", false), ("eth0", true), ("wlan0", false)]);
    }

    #[test] fn idle_is_the_literal_closed_state() {
        let status = |s: &str| status_with(|v| v["session"]["state"] = json!(s));
        assert!(view(&status("closed")).unwrap().idle);
        for s in ["starting", "connecting", "connected", "reconnecting"] { assert!(!view(&status(s)).unwrap().idle, "{s}"); }
    }

    #[test]
    fn states_map_to_the_contract() {
        let state = |s: &str| view(&status_with(|v| v["session"]["state"] = json!(s))).unwrap().state;
        assert_eq!(["closed", "starting", "connecting", "authenticating", "tunnel_ready", "connected", "reconnecting"].map(state),
            [EngineState::Closed, EngineState::Closed, EngineState::Connecting, EngineState::Authenticating,
             EngineState::TunnelReady, EngineState::Connected, EngineState::Reconnecting]);
        let v = view(&status_with(|v| {
            v["paths"] = json!([{"interface": "a", "state": "standby"}, {"interface": "b", "state": "degraded"}, {"interface": "c", "state": "closed"}]);
            v["multipath"]["redundant_paused"] = json!(true);
            v["multipath"]["scheduler"].as_object_mut().unwrap().remove("requested");
        })).unwrap();
        assert_eq!(v.paths.iter().map(|p| p.1.clone()).collect::<Vec<_>>(), [PathStatus::Standby, PathStatus::Degraded, PathStatus::Closed]);
        assert!(v.redundant_paused);
        assert_eq!(v.scheduler.requested, "");
    }

    #[test]
    fn notify_is_for_live_records_that_drive_no_state() {
        let m = |ty: &str, live: bool| event(&ev("error", ty, "m", json!({})), live).unwrap().record.unwrap().1.message.unwrap();
        assert!(m("client.disk_full", true).notify);
        assert_eq!(m("client.disk_full", true).level, MsgLevel::Error);
        assert!(!m("client.disk_full", false).notify);
        for ty in ["session.closed", "path.closed", "multipath.redundant_paused"] { assert!(!m(ty, true).notify, "{ty}"); }
    }

    #[test]
    fn error_codes_map_to_the_contract() {
        let code = |c: i64| session_error(&json!({"code": c, "message": "m"})).unwrap().code;
        for c in [1005, 1012, 1004] { assert_eq!(code(c), ErrorCode::Unreachable); }
        assert_eq!(code(1006), ErrorCode::TlsFailed);
        assert_eq!(code(1007), ErrorCode::AuthFailed);
        assert_eq!(code(1013), ErrorCode::Protocol);
        for c in [1003, 1014, 9999] { assert_eq!(code(c), ErrorCode::Engine); }
        assert!(session_error(&Value::Null).is_none());
    }

    #[test]
    fn hello_requires_instance_id() {
        let h = json!({"endpoint_version": "0.22.0", "capabilities": ["status", "events", "session"], "instance_id": "A"});
        assert_eq!(link(&h).unwrap(), Link { version: "0.22.0".into(), instance: "A".into() });
        let e = link(&json!({"endpoint_version": "0.22.0", "capabilities": ["status", "events", "session"]})).unwrap_err();
        assert_eq!(e.code, ErrorCode::ServiceUnavailable);
        assert!(e.detail.unwrap().contains("instance_id"));
        let e = link(&json!({"endpoint_version": "0.22.0", "capabilities": ["status", "events"], "instance_id": "A"})).unwrap_err();
        assert_eq!(e.code, ErrorCode::ServiceUnavailable);
        assert!(e.detail.unwrap().contains("session"));
    }

    #[test]
    fn warning_events_become_messages() {
        let e = event(&ev("warning", "path.degraded", "Path state changed to degraded", json!({})), true).unwrap();
        let (g, r) = e.record.unwrap();
        assert_eq!(g, 3);
        let m = r.message.unwrap();
        assert_eq!(m.level, MsgLevel::Warn);
        assert!(!m.notify);
        assert!(!r.failure);
        let e = event(&ev("info", "session.connected", "Session state changed to connected", json!({})), true).unwrap();
        assert!(e.record.unwrap().1.message.is_none());
        let e = event(&ev("info", "multipath.redundant_resumed", "Redundant mode resumed", json!({})), true).unwrap();
        assert_eq!(e.record.unwrap().1.message.unwrap().level, MsgLevel::Info);
    }

    #[test]
    fn failure_is_live_only() {
        let r = ev("warning", "session.reconnecting", "Session state changed to reconnecting",
                   json!({"last_error": {"code": 1012, "message": "connection closed"}}));
        let (_, rec) = event(&r, true).unwrap().record.unwrap();
        assert!(rec.failure);
        assert_eq!(rec.message.unwrap().text, "Session state changed to reconnecting: connection closed");
        assert!(!event(&r, false).unwrap().record.unwrap().1.failure);
        let c = ev("info", "session.closed", "Session state changed to closed", json!({"last_error": null}));
        let (_, rec) = event(&c, true).unwrap().record.unwrap();
        assert!(!rec.failure);
        assert!(rec.message.is_none());
    }

    #[test]
    fn event_needs_a_sequence() {
        let mut r = ev("info", "path.active", "m", json!({}));
        r.as_object_mut().unwrap().remove("session_generation");
        assert_eq!(event(&r, true).unwrap().record, None);
        r.as_object_mut().unwrap().remove("sequence");
        assert!(event(&r, true).is_none());
        let seqs: Vec<u64> = listed(&j(EVENTS_LIST), true).iter().map(|e| e.sequence).collect();
        assert_eq!(seqs, vec![6, 7]);
        assert_eq!(notified(&j(NOTIFY), true).unwrap().sequence, 12);
        assert_eq!(list_params(5), json!({"since": 5, "limit": 100}));
    }

    #[test]
    fn connect_reply_errors() {
        let e = |code, m: &str| rpc_error(&crate::cmp::RpcError { code, message: m.into() });
        let x = e(1002, "--server is required for client mode").unwrap();
        assert_eq!(x.code, ErrorCode::InvalidSettings);
        assert_eq!(x.detail.as_deref(), Some("--server is required for client mode"));
        assert!(e(1015, "busy").is_none());
        assert_eq!(e(-32603, "internal").unwrap().code, ErrorCode::Engine);
        assert_eq!(generation_of(&json!({"session_generation": 4})), Some(4));
        assert_eq!(generation_of(&json!({})), None);
    }

    const STATS_REORDER: &str = r#"{
      "delivered": 120, "too_late_drop": 0, "duplicate_drop": 0, "per_flow_limit_drop": 0, "pool_drop": 0,
      "reset_discard": 0, "gap": 9, "gap_filled": 7, "gap_timeout": 2, "gap_overflow": 0, "gap_demote": 0,
      "gap_reset": 0, "ack_demote": 0, "window_slide": 0, "residence_max_us": 0,
      "buffered_p50_ms": 0.0, "buffered_p99_ms": 0.0,
      "residence_buckets": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
    }"#;

    #[test]
    fn reorder_counters_and_buckets() {
        let mut r = j(STATS_REORDER);
        assert_eq!(reorder_stats(&r, 42), ReorderStats {
            epoch_ms: 42, delivered: 120, gap: 9, gap_filled: 7, gap_timeout: 2, residence_buckets: Some((1..=12).collect()),
        });
        r["residence_buckets"] = json!([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(reorder_stats(&r, 0).residence_buckets, None);
        r["residence_buckets"] = json!([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, -1]);
        assert_eq!(reorder_stats(&r, 0).residence_buckets, None);
        r.as_object_mut().unwrap().remove("residence_buckets");
        assert_eq!(reorder_stats(&r, 0).residence_buckets, None);
        assert_eq!(reorder_stats(&json!({}), 0),
            ReorderStats { epoch_ms: 0, delivered: 0, gap: 0, gap_filled: 0, gap_timeout: 0, residence_buckets: None });
    }
}
