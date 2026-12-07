//! mqvpn:// connection links: a port of mqvpn's `mqvpn_link_parse` (`src/mqvpn_link.c`), as strict
//! as the original. Nothing here may print the access key: `Link` and `ParsedLink` have no `Debug`.

use serde::Serialize;

/// Carries no text from the link.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LinkError {
    Invalid,
    /// Parses, but the key is not valid UTF-8 or has whitespace at either end (mobile's
    /// `MqvpnSdk.parseLink` / `SettingsViewModel.offerLink`).
    UnusableKey,
}

pub struct Link {
    pub host: String,
    pub port: u16,
    pub auth_key: String,
    pub pin: String,
}

/// `parse_link`'s result, for the settings form only.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedLink {
    pub server_addr: String,
    pub auth_key: String,
    pub server_pin: String,
}

const LINK_SCHEME: &str = "mqvpn://";

fn hexval(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// Percent-decode s once into at most cap - 1 bytes (cap counts C's NUL). '+' stays '+'. None on a
/// broken escape, a NUL or control character, or overflow.
fn pct_decode(s: &[u8], cap: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let mut c = s[i];
        if c == b'%' {
            if i + 2 >= s.len() { return None; }
            c = hexval(s[i + 1])? * 16 + hexval(s[i + 2])?;
            i += 2;
        } else if !(c.is_ascii_alphanumeric() || b"-._~".contains(&c)) {
            // A raw '=', ';' or '?' would let "key=k;pin=..." swallow the pin into the key: anything
            // else must be percent-encoded.
            return None;
        }
        if c < 0x20 || c == 0x7f { return None; }
        if out.len() + 1 >= cap { return None; }
        out.push(c);
        i += 1;
    }
    Some(out)
}

/// mqvpn_pin_decode(): exactly 43 chars of canonical base64url (unused trailing bits zero).
fn pin_ok(s: &[u8]) -> bool {
    let v = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    };
    s.len() == 43 && s.iter().all(|&c| v(c).is_some()) && v(s[42]).unwrap() & 3 == 0
}

/// Trims surrounding whitespace first, as mobile's `offerLink`; then exactly `mqvpn_link_parse`.
pub fn parse(text: &str) -> Result<Link, LinkError> {
    use LinkError::Invalid;
    let rest = text.trim().strip_prefix(LINK_SCHEME).ok_or(Invalid)?.as_bytes();
    if rest.contains(&b'#') { return Err(Invalid); }

    let (auth, query) = match rest.iter().position(|&c| c == b'?') {
        Some(q) => (&rest[..q], &rest[q + 1..]),
        None => (rest, &b""[..]),
    };
    if auth.contains(&b'/') || auth.contains(&b'@') { return Err(Invalid); }

    // authority: host [":" port]
    let (host, portp): (&[u8], Option<&[u8]>);
    if auth.first() == Some(&b'[') {
        let rb = auth.iter().position(|&c| c == b']').ok_or(Invalid)?;
        host = &auth[1..rb];
        let after = &auth[rb + 1..];
        portp = match after.split_first() {
            None => None,
            Some((b':', p)) => Some(p),
            Some(_) => return Err(Invalid),
        };
        if !host.contains(&b':') { return Err(Invalid); }
        if host.iter().any(|&c| hexval(c).is_none() && c != b':' && c != b'.') { return Err(Invalid); }
    } else {
        let colon = auth.iter().position(|&c| c == b':');
        host = &auth[..colon.unwrap_or(auth.len())];
        portp = colon.map(|i| &auth[i + 1..]);
        if portp.is_some_and(|p| p.contains(&b':')) { return Err(Invalid); } // bare IPv6
        if !host.iter().all(|&c| c.is_ascii_alphanumeric() || b".-_".contains(&c)) { return Err(Invalid); }
    }
    if host.is_empty() || host.len() >= 256 { return Err(Invalid); }

    let mut port = 443;
    if let Some(p) = portp {
        if p.is_empty() || p.len() > 5 || !p.iter().all(u8::is_ascii_digit) { return Err(Invalid); }
        port = p.iter().fold(0u32, |n, &d| n * 10 + u32::from(d - b'0'));
        if !(1..=65535).contains(&port) { return Err(Invalid); }
    }

    // query: split on '&' and the first '=', then decode each value once
    let (mut key, mut pin) = (None, None);
    let mut p = query;
    while !p.is_empty() {
        let seg = &p[..p.iter().position(|&c| c == b'&').unwrap_or(p.len())];
        let (name, val) = match seg.iter().position(|&c| c == b'=') {
            Some(eq) => (&seg[..eq], &seg[eq + 1..]),
            None => (seg, &b""[..]),
        };
        match name {
            b"key" if key.is_none() => key = Some(pct_decode(val, 256).filter(|k| !k.is_empty()).ok_or(Invalid)?),
            b"pin" if pin.is_none() => pin = Some(pct_decode(val, 44).filter(|v| pin_ok(v)).ok_or(Invalid)?),
            // A repeated key or pin, or any other name ("PIN", "xpin", ""): an error, never ignored, as a
            // dropped pin would silently weaken the link.
            _ => return Err(Invalid),
        }
        p = &p[seg.len()..];
        if let Some((b'&', tail)) = p.split_first() {
            if tail.is_empty() { return Err(Invalid); } // trailing '&'
            p = tail;
        }
    }
    let key = key.ok_or(Invalid)?;

    let auth_key = String::from_utf8(key).map_err(|_| LinkError::UnusableKey)?;
    if auth_key.trim() != auth_key { return Err(LinkError::UnusableKey); }
    Ok(Link {
        // host and pin are ASCII once validated
        host: String::from_utf8_lossy(host).into_owned(),
        port: port as u16,
        auth_key,
        pin: pin.map(|v| String::from_utf8_lossy(&v).into_owned()).unwrap_or_default(),
    })
}

/// `host:port`, an IPv6 host in brackets.
pub fn server_addr(l: &Link) -> String {
    if l.host.contains(':') { format!("[{}]:{}", l.host, l.port) } else { format!("{}:{}", l.host, l.port) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LinkError::*;

    // the cases of mqvpn tests/test_link.c, in its order; links are the C literals
    const PIN: &str = "I7FvtHlDziB1xdZGyn_LS3mEDKTQoCGvgGp4_4HRzvM";

    fn ok(link: &str, host: &str, port: u16, key: &str, pin: &str) {
        let Ok(l) = parse(link) else { panic!("rejected: {link}") };
        assert_eq!((l.host.as_str(), l.port, l.auth_key.as_str(), l.pin.as_str()), (host, port, key, pin), "{link}");
    }
    fn bad(link: &str) {
        assert!(matches!(parse(link), Err(Invalid)), "accepted: {link}");
    }

    #[test] fn c_accepts() {
        ok(&format!("mqvpn://203.0.113.5:443?key=abc&pin={PIN}"), "203.0.113.5", 443, "abc", PIN);
        ok("mqvpn://203.0.113.5?key=abc", "203.0.113.5", 443, "abc", "");
        ok("mqvpn://[2001:db8::1]:8443?key=k", "2001:db8::1", 8443, "k", "");
        ok("mqvpn://[2001:db8::1]?key=k", "2001:db8::1", 443, "k", "");
        ok("mqvpn://vpn.example.com:65535?key=k", "vpn.example.com", 65535, "k", "");
        bad("mqvpn://h?x=1&key=k");
        ok("mqvpn://h?key=a%2Bb%2Fc%3D%3d", "h", 443, "a+b/c==", ""); // decoded once
        ok("mqvpn://h?key=%2541", "h", 443, "%41", ""); // decoded once
    }

    // "format / parse round trip": the links mqvpn_link_format() produces there, parsed as its ok() does
    #[test] fn c_round_trip_parses() {
        ok(&format!("mqvpn://vpn.example.com:443?key=a%2Bb%2Fc%3D%3D&pin={PIN}"), "vpn.example.com", 443, "a+b/c==", PIN);
        ok("mqvpn://[2001:db8::1]:8443?key=k~._-", "2001:db8::1", 8443, "k~._-", "");
    }

    #[test] fn c_rejects() {
        for l in ["https://h?key=k", "mqvpn:h?key=k", "", "mqvpn://user@h?key=k", "mqvpn://h/x?key=k",
            "mqvpn://h?key=k#frag", "mqvpn://h#?key=k", "mqvpn://h", "mqvpn://h?"] { bad(l); }
        bad(&format!("mqvpn://h?pin={PIN}"));
        for l in ["mqvpn://h?key=", "mqvpn://h?key", "mqvpn://h?key=k&key=k"] { bad(l); }
        bad(&format!("mqvpn://h?key=k&pin={PIN}&pin={PIN}"));
        for l in ["mqvpn://h?key=%zz", "mqvpn://h?key=%0", "mqvpn://h?key=%", "mqvpn://h?key=ab%", "mqvpn://h?key=%00",
            "mqvpn://h?key=%0a", "mqvpn://h?key=a%7F",
            "mqvpn://h?key=k&pin=I7FvtHlDziB1xdZGyn_LS3mEDKTQoCGvgGp4_4HRzv",
            "mqvpn://h?key=k&pin=I7FvtHlDziB1xdZGyn+LS3mEDKTQoCGvgGp4/4HRzvM",
            "mqvpn://h?key=k&pin=I7FvtHlDziB1xdZGyn_LS3mEDKTQoCGvgGp4_4HRzvN", // bits
            "mqvpn://h?key=k&pin="] { bad(l); }
    }

    #[test] fn c_rejects_look_alike_names() {
        for l in ["mqvpn://h?key=k&PIN=", "mqvpn://h?key=k&pin =", "mqvpn://h?key=k&pin\t=", "mqvpn://h?key=k& pin="] {
            bad(&format!("{l}{PIN}"));
        }
        bad("mqvpn://h?KEY=k");
        bad("mqvpn://h?Key=k&key=k");
        bad(&format!("mqvpn://h?key=k&%70in={PIN}"));
        bad("mqvpn://h?key=k&p%69n=x");
    }

    #[test] fn c_rejects_other_params_and_slipped_separators() {
        bad("mqvpn://h?key=k&x=1");
        bad("mqvpn://h?key=k&pinx=1");
        for l in ["mqvpn://h?key=k&xpin=", "mqvpn://h?key=k&=pin=", "mqvpn://h?key=k;pin=", "mqvpn://h?key=k?pin=",
            "mqvpn://h?key=kpin="] { bad(&format!("{l}{PIN}")); }
        bad("mqvpn://h?key=k&");
        bad(&format!("mqvpn://h?key=k&&pin={PIN}"));
        for l in ["mqvpn://h?key=a+b", "mqvpn://h?key=a/b", "mqvpn://h?key=k&keys=1"] { bad(l); }
    }

    #[test] fn c_rejects_authority() {
        for l in ["mqvpn://h:0?key=k", "mqvpn://h:65536?key=k", "mqvpn://h:44a?key=k", "mqvpn://h:?key=k",
            "mqvpn://h:-1?key=k", "mqvpn://[2001:db8::1]:?key=k", "mqvpn://[2001:db8::1?key=k",
            "mqvpn://[2001:db8::1]x?key=k", "mqvpn://[]:443?key=k", "mqvpn://[example.com]?key=k",
            "mqvpn://2001:db8::1?key=k", "mqvpn://2001:db8::1:443?key=k", "mqvpn://:443?key=k", "mqvpn://?key=k"] { bad(l); }
    }

    #[test] fn c_size_limits() {
        let a = |n| "a".repeat(n);
        ok(&format!("mqvpn://h?key={}", a(255)), "h", 443, &a(255), "");
        bad(&format!("mqvpn://h?key={}", a(256)));
        bad(&format!("mqvpn://h?key={}", a(300)));
        ok(&format!("mqvpn://{}?key=k", a(255)), &a(255), 443, "k", "");
        bad(&format!("mqvpn://{}?key=k", a(256)));
    }

    #[test] fn ipv6_and_escaped_key() {
        let pin = "A".repeat(43);
        let l = parse(&format!(" mqvpn://[2001:db8::1]:8443?key=a%2Fb&pin={pin} \n")).unwrap();
        assert_eq!((l.host.as_str(), l.port, l.auth_key.as_str(), l.pin.len()), ("2001:db8::1", 8443, "a/b", 43));
        assert_eq!(server_addr(&l), "[2001:db8::1]:8443");
        assert_eq!(parse("mqvpn://h?key=k").unwrap().port, 443);
    }

    #[test] fn unusable_keys() {
        assert!(matches!(parse("mqvpn://h?key=%FF"), Err(LinkError::UnusableKey)));
        assert!(matches!(parse("mqvpn://h?key=%20k"), Err(LinkError::UnusableKey)));
        assert!(matches!(parse("https://h?key=k"), Err(LinkError::Invalid)));
    }

    #[test] fn reject_serializes_as_contract() {
        assert_eq!(serde_json::to_value(Invalid).unwrap(), "invalid");
        assert_eq!(serde_json::to_value(UnusableKey).unwrap(), "unusableKey");
        let p = ParsedLink { server_addr: "h:443".into(), auth_key: "k".into(), server_pin: "".into() };
        assert_eq!(serde_json::to_value(p).unwrap(), serde_json::json!({"serverAddr":"h:443","authKey":"k","serverPin":""}));
    }
}
