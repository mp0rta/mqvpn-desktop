//! mqvpn:// connection links: `mqvpn://host[:port]?key=<pct-encoded>[&pin=<43 base64url>]`.
//! A port of mqvpn's mqvpn_link_parse() (src/mqvpn_link.c) and mqvpn_pin_decode() (src/mqvpn_pin.h):
//! anything the engine refuses is refused here too, never repaired.

#[derive(Debug, PartialEq)]
pub struct Link {
    pub host: String,
    pub port: u16,
    pub auth_key: String,
    pub pin: String, // "" when the link carries none
}

#[derive(Debug, PartialEq)]
pub enum LinkError {
    Invalid,
    /// Well-formed, but the key is not text the settings can hold as it is (as the mobile apps).
    UnusableKey,
}

impl Link {
    /// The form the Server address field holds.
    pub fn server_addr(&self) -> String {
        if self.host.contains(':') { format!("[{}]:{}", self.host, self.port) } else { format!("{}:{}", self.host, self.port) }
    }
}

const HOST_MAX: usize = 255;
const KEY_MAX: usize = 255;

/// Exactly 43 characters of canonical base64url: 258 bits carrying 256, so the last two are zero.
pub fn pin_valid(s: &str) -> bool {
    let b = s.as_bytes();
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    };
    b.len() == 43 && b.iter().all(|&c| val(c).is_some()) && val(b[42]).is_some_and(|v| v & 3 == 0)
}

fn pct_decode(s: &[u8]) -> Option<Vec<u8>> {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let mut c = s[i];
        if c == b'%' {
            if i + 2 >= s.len() { return None; }
            c = hex(s[i + 1])? * 16 + hex(s[i + 2])?;
            i += 2;
        } else if !(c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_' | b'~')) {
            // a raw '=', ';' or '?' could let the key swallow the pin: everything else must be encoded
            return None;
        }
        if c < 0x20 || c == 0x7f { return None; }
        out.push(c);
        i += 1;
    }
    Some(out)
}

pub fn parse(link: &str) -> Result<Link, LinkError> {
    use LinkError::Invalid;
    let rest = link.strip_prefix("mqvpn://").ok_or(Invalid)?;
    if rest.contains('#') || rest.contains('\0') { return Err(Invalid); }
    let (auth, query) = rest.split_once('?').unwrap_or((rest, ""));
    if auth.contains('/') || auth.contains('@') { return Err(Invalid); }

    let (host, port) = if let Some(v6) = auth.strip_prefix('[') {
        let (h, after) = v6.split_once(']').ok_or(Invalid)?;
        let port = match after { "" => None, a => Some(a.strip_prefix(':').ok_or(Invalid)?) };
        if !h.contains(':') || !h.bytes().all(|c| c.is_ascii_hexdigit() || c == b':' || c == b'.') { return Err(Invalid); }
        (h, port)
    } else {
        let (h, port) = match auth.split_once(':') { Some((h, p)) => (h, Some(p)), None => (auth, None) };
        if !h.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_')) { return Err(Invalid); }
        (h, port) // a bare IPv6 address fails below: its "port" holds a ':'
    };
    if host.is_empty() || host.len() > HOST_MAX { return Err(Invalid); }
    let port: u16 = match port {
        None => 443,
        Some(p) if !p.is_empty() && p.len() <= 5 && p.bytes().all(|c| c.is_ascii_digit()) => {
            p.parse().ok().filter(|&n| n >= 1).ok_or(Invalid)?
        }
        Some(_) => return Err(Invalid),
    };

    let (mut key, mut pin): (Option<Vec<u8>>, Option<String>) = (None, None);
    if !query.is_empty() {
        for part in query.split('&') {
            // only key and pin exist; an unknown, empty or look-alike name is an error, never ignored
            match part.split_once('=') {
                Some(("key", v)) if key.is_none() => {
                    let k = pct_decode(v.as_bytes()).filter(|k| !k.is_empty() && k.len() <= KEY_MAX).ok_or(Invalid)?;
                    key = Some(k);
                }
                Some(("pin", v)) if pin.is_none() => {
                    let p = pct_decode(v.as_bytes()).and_then(|p| String::from_utf8(p).ok()).filter(|p| pin_valid(p)).ok_or(Invalid)?;
                    pin = Some(p);
                }
                _ => return Err(Invalid),
            }
        }
    }
    let key = String::from_utf8(key.ok_or(Invalid)?).map_err(|_| LinkError::UnusableKey)?;
    if key.trim() != key { return Err(LinkError::UnusableKey); }
    Ok(Link { host: host.into(), port, auth_key: key, pin: pin.unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    const PIN: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"; // 43 x 'A'

    #[test] fn parses_host_port_key_and_pin() {
        let l = parse(&format!("mqvpn://vpn.example.com:4433?key=k%2Fy%3D&pin={PIN}")).unwrap();
        assert_eq!(l, Link { host: "vpn.example.com".into(), port: 4433, auth_key: "k/y=".into(), pin: PIN.into() });
        assert_eq!(l.server_addr(), "vpn.example.com:4433");
    }
    #[test] fn port_defaults_to_443_and_pin_is_optional() {
        let l = parse("mqvpn://203.0.113.10?key=abc").unwrap();
        assert_eq!((l.port, l.pin.as_str(), l.server_addr().as_str()), (443, "", "203.0.113.10:443"));
    }
    #[test] fn ipv6_needs_brackets() {
        assert_eq!(parse("mqvpn://[2001:db8::1]:8443?key=k").unwrap().server_addr(), "[2001:db8::1]:8443");
        assert_eq!(parse("mqvpn://[2001:db8::1]?key=k").unwrap().port, 443);
        for bad in ["mqvpn://2001:db8::1?key=k", "mqvpn://[2001:db8::1?key=k", "mqvpn://[example.com]:1?key=k", "mqvpn://[::1]x?key=k"] {
            assert_eq!(parse(bad), Err(LinkError::Invalid), "{bad}");
        }
    }
    #[test] fn refuses_what_the_engine_refuses() {
        for bad in [
            "https://h?key=k", "mqvpn://?key=k", "mqvpn://h", "mqvpn://h?", "mqvpn://h?pin=x", "mqvpn://h?key=",
            "mqvpn://h?key=k&", "mqvpn://h?key=k&key=k", "mqvpn://h?key=k&PIN=x", "mqvpn://h?key=k&x=1", "mqvpn://h?key",
            "mqvpn://h?key=a=b", "mqvpn://h?key=a b", "mqvpn://h?key=%zz", "mqvpn://h?key=%4", "mqvpn://h?key=%0a",
            "mqvpn://h/p?key=k", "mqvpn://u@h?key=k", "mqvpn://h?key=k#f", "mqvpn://h:0?key=k", "mqvpn://h:65536?key=k",
            "mqvpn://h:?key=k", "mqvpn://h:12a?key=k", "mqvpn://h h?key=k",
        ] {
            assert_eq!(parse(bad), Err(LinkError::Invalid), "{bad}");
        }
        assert_eq!(parse(&format!("mqvpn://h?key=k&pin={}", &PIN[1..])), Err(LinkError::Invalid)); // 42 chars
        assert_eq!(parse(&format!("mqvpn://h?key=k&pin={}B", &PIN[1..])), Err(LinkError::Invalid)); // trailing bits set
    }
    #[test] fn a_key_the_settings_cannot_hold_is_named() {
        assert_eq!(parse("mqvpn://h?key=%20k"), Err(LinkError::UnusableKey));
        assert_eq!(parse("mqvpn://h?key=%ff"), Err(LinkError::UnusableKey));
    }
    #[test] fn pin_is_43_canonical_base64url() {
        assert!(pin_valid(PIN) && pin_valid("abcdefghijklmnopqrstuvwxyz0123456789-_ABCDg"));
        assert!(!pin_valid("") && !pin_valid(&format!("{PIN}A")) && !pin_valid(&PIN.replace('A', "+")));
    }
}
