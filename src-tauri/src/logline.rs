use crate::model::{ConnPhase, ConnState, ErrorCode, PathStatus};

#[derive(Clone, Debug, PartialEq)]
pub enum LogEvent {
    State { from: String, to: String },
    Path { iface: String, status: Option<PathStatus> },
    Reconnect { delay_sec: u32 },
    TunnelClosed { reason: String },
}

/// Parses `HH:MM:SS.mmm [INF] msg`; libmqvpn's own `[lib]` lines are ignored.
pub fn parse_line(line: &str) -> Option<LogEvent> {
    let rest = line.split_once(' ')?.1;
    // The CLI verifies certs inside the library, so a rejection closes as plain "connection closed"; this line is the only TLS signal.
    if rest == "[ERR] [lib] TLS certificate verification failed" {
        return Some(LogEvent::TunnelClosed { reason: "TLS error".into() });
    }
    let msg = rest.strip_prefix("[INF] ")?;
    if msg.starts_with("[lib]") {
        return None;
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
        assert_eq!(parse_line("12:00:01.234 [ERR] [lib] TLS certificate verification failed"), Some(LogEvent::TunnelClosed{reason:"TLS error".into()}));
        assert_eq!(parse_line("12:00:01.234 [ERR] [lib] something else"), None);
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
