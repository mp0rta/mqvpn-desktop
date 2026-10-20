use crate::model::{ConnPhase, ConnState, EngineMessage, ErrorCode, MsgLevel, PathStatus};

#[derive(Clone, Debug, PartialEq)]
pub enum LogEvent {
    State { from: String, to: String },
    Path { iface: String, status: Option<PathStatus> },
    Reconnect { delay_sec: u32 },
    TunnelClosed { reason: String },
    /// `server: None` = the server did not report which scheduler it applied.
    ServerScheduler { server: Option<String> },
}

/// The message of a libmqvpn line: after `[lib] ` and the `[conn:N] ` tag the client library puts on its own lines (not xquic's).
fn lib_msg(s: &str) -> Option<&str> {
    let m = s.strip_prefix("[lib] ")?;
    match m.strip_prefix("[conn:").and_then(|r| r.split_once("] ")) {
        Some((n, r)) if n.parse::<u32>().is_ok() => Some(r),
        _ => Some(m),
    }
}

/// Parses `HH:MM:SS.mmm [INF] msg`; libmqvpn's own `[lib]` lines are ignored, except the server-scheduler report.
pub fn parse_line(line: &str) -> Option<LogEvent> {
    let rest = line.split_once(' ')?.1;
    // The CLI verifies certs inside the library, so a rejection closes as plain "connection closed"; this line is the only TLS signal.
    if rest.strip_prefix("[ERR] ").and_then(lib_msg) == Some("TLS certificate verification failed") {
        return Some(LogEvent::TunnelClosed { reason: "TLS error".into() });
    }
    let msg = rest.strip_prefix("[INF] ")?;
    if let Some(lib) = lib_msg(msg) {
        if let Some(r) = lib.strip_prefix("server scheduler: ") {
            return Some(LogEvent::ServerScheduler { server: Some(r.split_whitespace().next()?.into()) });
        }
        return lib.starts_with("server did not report its scheduler").then_some(LogEvent::ServerScheduler { server: None });
    }
    if let Some(r) = msg.strip_prefix("state: ") {
        let (from, to) = r.split_once(" → ").or_else(|| r.split_once(" -> "))?;
        return Some(LogEvent::State { from: from.trim().into(), to: to.trim().into() });
    }
    if let Some(r) = msg.strip_prefix("path ") {
        let (_, r) = r.split_once(" (")?;
        let (iface, r) = r.split_once(") -> ")?;
        if iface.is_empty() || iface == "?" {
            return None;
        }
        let status = match r.trim() {
            "pending" => Some(PathStatus::Pending),
            "active" => Some(PathStatus::Active),
            "degraded" => Some(PathStatus::Degraded),
            "standby" => Some(PathStatus::Standby),
            "closed" => Some(PathStatus::Closed),
            "unknown" => None,
            _ => return None,
        };
        return Some(LogEvent::Path { iface: iface.into(), status });
    }
    if let Some(r) = msg.strip_prefix("reconnect scheduled in ") {
        let delay_sec = r.strip_suffix(" seconds")?.parse().ok()?;
        return Some(LogEvent::Reconnect { delay_sec });
    }
    msg.strip_prefix("tunnel closed: ")
        .map(|r| LogEvent::TunnelClosed { reason: r.trim().into() })
}

/// Every `[WRN]`/`[ERR]` line, bare `error: …` line and the two redundant-mode notices, for the Engine messages list.
pub fn engine_message(line: &str, now_ms: i64) -> Option<EngineMessage> {
    // main.c prints argument/startup errors with fprintf(stderr): no timestamp, no level tag.
    let bare = line.trim();
    if bare.starts_with("error: ") {
        return Some(EngineMessage { epoch_ms: now_ms, level: MsgLevel::Error, text: bare.into(), code: None, notify: true });
    }
    let rest = line.split_once(' ')?.1;
    let (level, text) = if let Some(t) = rest.strip_prefix("[WRN] ") {
        (MsgLevel::Warn, t)
    } else if let Some(t) = rest.strip_prefix("[ERR] ") {
        (MsgLevel::Error, t)
    } else {
        (MsgLevel::Info, rest.strip_prefix("[INF] ")?)
    };
    let text = lib_msg(text).unwrap_or(text);
    let (level, code) = if level != MsgLevel::Info {
        (level, None)
    } else if text.starts_with("redundant mode: no path can carry the stream alone") {
        (MsgLevel::Warn, Some("redundant-paused"))
    } else if text.starts_with("redundant mode: sending copies on every path again") {
        (MsgLevel::Info, Some("redundant-resumed"))
    } else {
        return None;
    };
    // xquic diagnostics are list-only; a line that also drives state (the cert rejection) already has its own banner.
    let notify = !text.starts_with("[xquic]") && parse_line(line).is_none();
    Some(EngineMessage { epoch_ms: now_ms, level, text: text.into(), code: code.map(Into::into), notify })
}

pub fn engine_state(name: &str) -> Option<(ConnState, Option<ConnPhase>)> {
    use ConnPhase::*;
    use ConnState::*;
    Some(match name {
        "CONNECTING" => (Connecting, Some(Contacting)),
        "AUTHENTICATING" => (Connecting, Some(Authenticating)),
        "TUNNEL_READY" => (Connecting, Some(TunnelSetup)),
        "ESTABLISHED" => (On, None),
        "RECONNECTING" => (Reconnecting, None),
        "IDLE" | "CLOSED" => (Off, None),
        _ => return None,
    })
}

pub fn close_reason_code(reason: &str) -> Option<ErrorCode> {
    match reason {
        "OK" => None,
        "connection timeout" => Some(ErrorCode::Unreachable),
        "TLS error" => Some(ErrorCode::TlsFailed),
        // libmqvpn never emits MQVPN_ERR_TIMEOUT: drops and first-connect failures arrive as "connection closed".
        "connection closed" => Some(ErrorCode::Unreachable),
        "authentication failure" => Some(ErrorCode::AuthFailed),
        "protocol error" => Some(ErrorCode::Protocol),
        _ => Some(ErrorCode::Engine),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: &str = "12:00:01.234 [INF] ";
    #[test] fn parses_state_both_arrows() {
        assert_eq!(parse_line(&format!("{P}state: IDLE → CONNECTING")), Some(LogEvent::State{from:"IDLE".into(), to:"CONNECTING".into()}));
        assert_eq!(parse_line(&format!("{P}state: CONNECTING -> AUTHENTICATING")), Some(LogEvent::State{from:"CONNECTING".into(), to:"AUTHENTICATING".into()}));
    }
    #[test] fn parses_path_line_with_iface() {
        assert_eq!(parse_line(&format!("{P}path 3 (enp5s0) -> degraded")), Some(LogEvent::Path{iface:"enp5s0".into(), status:Some(PathStatus::Degraded)}));
        assert_eq!(parse_line(&format!("{P}path 0 (enp4s0) -> unknown")), Some(LogEvent::Path{iface:"enp4s0".into(), status:None}));
    }
    #[test] fn ignores_unattributed_and_noise() {
        for l in ["path 1 -> active", "path 9 (?) -> active", "[lib] state: IDLE → CONNECTING", "garbage"] {
            assert_eq!(parse_line(&format!("{P}{l}")), None, "{l}");
        }
        assert_eq!(parse_line("12:00:01.234 [DBG] path[handle=0 name=enp4s0] x"), None);
        assert_eq!(parse_line("12:00:01.234 [WRN] state: IDLE → CONNECTING"), None);
    }
    #[test] fn parses_reconnect_and_close() {
        assert_eq!(parse_line(&format!("{P}reconnect scheduled in 5 seconds")), Some(LogEvent::Reconnect{delay_sec:5}));
        assert_eq!(parse_line(&format!("{P}tunnel closed: authentication failure")), Some(LogEvent::TunnelClosed{reason:"authentication failure".into()}));
    }
    #[test] fn maps_engine_states() {
        assert_eq!(engine_state("CONNECTING"), Some((ConnState::Connecting, Some(ConnPhase::Contacting))));
        assert_eq!(engine_state("AUTHENTICATING"), Some((ConnState::Connecting, Some(ConnPhase::Authenticating))));
        assert_eq!(engine_state("TUNNEL_READY"), Some((ConnState::Connecting, Some(ConnPhase::TunnelSetup))));
        assert_eq!(engine_state("ESTABLISHED"), Some((ConnState::On, None)));
        assert_eq!(engine_state("RECONNECTING"), Some((ConnState::Reconnecting, None)));
        assert_eq!(engine_state("CLOSED"), Some((ConnState::Off, None)));
        assert_eq!(engine_state("?"), None);
    }
    #[test] fn library_cert_rejection_is_tls_error() {
        // the client library tags its own lines "[conn:N] "
        assert_eq!(parse_line("12:00:01.234 [ERR] [lib] [conn:0] TLS certificate verification failed"), Some(LogEvent::TunnelClosed{reason:"TLS error".into()}));
        assert_eq!(parse_line("12:00:01.234 [ERR] [lib] TLS certificate verification failed"), Some(LogEvent::TunnelClosed{reason:"TLS error".into()}));
        assert_eq!(parse_line("12:00:01.234 [ERR] [lib] something else"), None);
    }
    #[test] fn parses_server_scheduler_lines() {
        let l = |m: &str| parse_line(&format!("{P}[lib] [conn:1] {m}"));
        assert_eq!(l("server scheduler: minrtt (requested wlb)"), Some(LogEvent::ServerScheduler{server:Some("minrtt".into())}));
        assert_eq!(l("server scheduler: wlb_udp_pin (requested wlb)"), Some(LogEvent::ServerScheduler{server:Some("wlb_udp_pin".into())}));
        assert_eq!(l("server did not report its scheduler (requested wlb)"), Some(LogEvent::ServerScheduler{server:None}));
        assert_eq!(l("something else"), None);
        assert_eq!(parse_line(&format!("{P}[lib] server scheduler: wlb (requested wlb)")), Some(LogEvent::ServerScheduler{server:Some("wlb".into())}));
    }
    fn msg(line: &str) -> Option<EngineMessage> { engine_message(&format!("12:00:01.234 {line}"), 7) }
    #[test] fn engine_message_keeps_every_warning_and_error() {
        let m = msg("[WRN] [lib] path 2 is slow").unwrap();
        assert_eq!((m.epoch_ms, m.level, m.text.as_str(), m.code, m.notify), (7, MsgLevel::Warn, "path 2 is slow", None, true));
        let m = msg("[ERR] bad server address").unwrap();
        assert_eq!((m.level, m.text.as_str(), m.notify), (MsgLevel::Error, "bad server address", true));
        let m = msg("[ERR] [lib] [xquic] conn close").unwrap();
        assert_eq!((m.level, m.text.as_str(), m.notify), (MsgLevel::Error, "[xquic] conn close", false));
        assert!(!msg("[WRN] [lib] [xquic] retry").unwrap().notify);
    }
    #[test] fn engine_message_redundant_notices_carry_codes() {
        let p = msg("[INF] [lib] [conn:1] redundant mode: no path can carry the stream alone; sending without copies").unwrap();
        assert_eq!((p.level, p.code.as_deref(), p.notify), (MsgLevel::Warn, Some("redundant-paused"), true));
        let r = msg("[INF] [lib] [conn:1] redundant mode: sending copies on every path again").unwrap();
        assert_eq!((r.level, r.code.as_deref(), r.text.as_str()), (MsgLevel::Info, Some("redundant-resumed"), "redundant mode: sending copies on every path again"));
    }
    #[test] fn engine_message_skips_banner_for_lines_that_are_also_events() {
        // the cert rejection already surfaces as the tls-failed error; it stays in the list
        let m = msg("[ERR] [lib] [conn:0] TLS certificate verification failed").unwrap();
        assert_eq!((m.level, m.text.as_str(), m.notify), (MsgLevel::Error, "TLS certificate verification failed", false));
    }
    #[test] fn engine_message_takes_bare_error_lines() {
        // main.c prints these with fprintf(stderr), no timestamp or level tag
        let m = engine_message("error: expected HOST:PORT, got 'x'\n", 7).unwrap();
        assert_eq!((m.level, m.text.as_str(), m.code, m.notify, m.epoch_ms), (MsgLevel::Error, "error: expected HOST:PORT, got 'x'", None, true, 7));
        assert_eq!(engine_message("errors: none", 7), None);
    }
    #[test] fn engine_message_ignores_other_lines() {
        for l in ["[INF] state: IDLE → CONNECTING", "[INF] [lib] [conn:1] server scheduler: wlb (requested wlb)", "[INF] [lib] [conn:0] udp-tx: sends=0", "[DBG] [lib] x", "garbage"] {
            assert_eq!(msg(l), None, "{l}");
        }
    }
    #[test] fn maps_close_reasons() {
        assert_eq!(close_reason_code("connection timeout"), Some(ErrorCode::Unreachable));
        assert_eq!(close_reason_code("TLS error"), Some(ErrorCode::TlsFailed));
        assert_eq!(close_reason_code("authentication failure"), Some(ErrorCode::AuthFailed));
        assert_eq!(close_reason_code("protocol error"), Some(ErrorCode::Protocol));
        assert_eq!(close_reason_code("IP pool exhausted"), Some(ErrorCode::Engine));
        assert_eq!(close_reason_code("connection closed"), Some(ErrorCode::Unreachable));
        assert_eq!(close_reason_code("OK"), None);
    }
}
