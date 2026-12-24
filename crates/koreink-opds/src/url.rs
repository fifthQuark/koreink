// SPDX-License-Identifier: MIT OR Apache-2.0
//! Just enough of web addresses for catalogs: split one, resolve a relative link against the page
//! it came from (RFC 3986, section 5), and tell whether a host is on the local network.
//!
//! Written here rather than taken from the `url` crate, which brings Unicode tables the plugin does
//! not need (D53). Only `http` and `https` are accepted.

/// An absolute `http` or `https` address, split into parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    /// `http` or `https`, in lower case.
    pub scheme: String,
    /// The host as written, without user details or port, in lower case. IPv6 keeps its brackets.
    pub host: String,
    /// The port, when one is written.
    pub port: Option<u16>,
    /// The path, starting with `/`.
    pub path: String,
    /// What follows `?`, without it.
    pub query: Option<String>,
}

/// Longest address accepted.
pub const MAX_LEN: usize = 8192;

impl Url {
    /// Read an absolute address. User details (`name:secret@`) are refused, so a password can
    /// never sit in an address. Fragments are dropped.
    pub fn parse(s: &str) -> Option<Url> {
        let s = s.trim();
        if s.is_empty() || s.len() > MAX_LEN || s.chars().any(|c| c.is_control() || c == ' ') {
            return None;
        }
        let (scheme, rest) = s.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let rest = rest.split('#').next().unwrap_or("");
        let end = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains('@') || authority.is_empty() {
            return None;
        }
        let (host, port) = split_port(authority)?;
        if host.is_empty() || !host.chars().all(host_char) {
            return None;
        }
        let (path, query) = match tail.split_once('?') {
            Some((p, q)) => (p, Some(q.to_owned())),
            None => (tail, None),
        };
        let path = if path.is_empty() {
            "/".to_owned()
        } else {
            remove_dots(path)
        };
        Some(Url {
            scheme,
            host: host.to_ascii_lowercase(),
            port,
            path,
            query,
        })
    }

    /// Resolve `reference`, found on this page, to an absolute address.
    pub fn join(&self, reference: &str) -> Option<Url> {
        let r = reference.trim();
        if r.len() > MAX_LEN || r.chars().any(|c| c.is_control()) {
            return None;
        }
        let r = r.split('#').next().unwrap_or("");
        // A reference with its own scheme stands alone.
        if let Some(colon) = r.find(':') {
            let before = &r[..colon];
            if !before.is_empty()
                && !before.contains(['/', '?'])
                && before
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            {
                return Url::parse(r);
            }
        }
        if let Some(rest) = r.strip_prefix("//") {
            return Url::parse(&format!("{}://{rest}", self.scheme));
        }
        let (path_part, query) = match r.split_once('?') {
            Some((p, q)) => (p, Some(q.to_owned())),
            None => (r, None),
        };
        let mut out = self.clone();
        if path_part.is_empty() {
            if query.is_some() {
                out.query = query;
            }
            return Some(out);
        }
        out.path = if path_part.starts_with('/') {
            remove_dots(path_part)
        } else {
            let dir = match self.path.rfind('/') {
                Some(i) => &self.path[..=i],
                None => "/",
            };
            remove_dots(&format!("{dir}{path_part}"))
        };
        out.query = query;
        if out.path.chars().any(|c| c == ' ') {
            out.path = out.path.replace(' ', "%20");
        }
        Some(out)
    }

    /// Scheme, host and port: who is asked. Credentials go only to the catalog's own origin.
    pub fn origin(&self) -> (String, String, u16) {
        let port = self
            .port
            .unwrap_or(if self.scheme == "https" { 443 } else { 80 });
        (self.scheme.clone(), self.host.clone(), port)
    }

    /// True for `https`.
    pub fn is_secure(&self) -> bool {
        self.scheme == "https"
    }

    /// True when the host is this device or the local network, where a person may accept sending
    /// a password without encryption (docs/12).
    pub fn is_local(&self) -> bool {
        is_local_host(&self.host)
    }
}

impl std::fmt::Display for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}://{}", self.scheme, self.host)?;
        if let Some(p) = self.port {
            write!(f, ":{p}")?;
        }
        f.write_str(&self.path)?;
        if let Some(q) = &self.query {
            write!(f, "?{q}")?;
        }
        Ok(())
    }
}

fn host_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~[]:%".contains(c)
}

fn split_port(authority: &str) -> Option<(&str, Option<u16>)> {
    if authority.starts_with('[') {
        let close = authority.find(']')?;
        let host = &authority[..=close];
        let rest = &authority[close + 1..];
        return match rest.strip_prefix(':') {
            Some(p) if !p.is_empty() => Some((host, Some(p.parse().ok()?))),
            Some(_) => Some((host, None)),
            None if rest.is_empty() => Some((host, None)),
            None => None,
        };
    }
    match authority.rsplit_once(':') {
        Some((h, "")) => Some((h, None)),
        Some((h, p)) => Some((h, Some(p.parse().ok()?))),
        None => Some((authority, None)),
    }
}

/// RFC 3986 section 5.2.4.
fn remove_dots(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.len().saturating_sub(1);
    for (i, seg) in segments.iter().enumerate() {
        match *seg {
            "." => {
                if i == last {
                    out.push("");
                }
            }
            ".." => {
                if out.len() > 1 {
                    out.pop();
                }
                if i == last {
                    out.push("");
                }
            }
            s => out.push(s),
        }
    }
    let mut s = out.join("/");
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    s
}

/// This device and private address ranges (RFC 1918, RFC 4193, link-local), and `.local` names.
pub fn is_local_host(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']');
    if h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local();
    }
    if let Ok(ip) = h.parse::<std::net::Ipv6Addr>() {
        let first = ip.segments()[0];
        return ip.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80;
    }
    false
}

/// Percent-encode text for a query value.
pub fn encode_query_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(base: &str, r: &str) -> String {
        Url::parse(base)
            .and_then(|b| b.join(r))
            .map(|u| u.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn rfc3986_examples() {
        // RFC 3986 section 5.4, with an http base. Fragments are dropped.
        let base = "http://a/b/c/d;p?q";
        for (r, want) in [
            ("g", "http://a/b/c/g"),
            ("./g", "http://a/b/c/g"),
            ("g/", "http://a/b/c/g/"),
            ("/g", "http://a/g"),
            ("//g", "http://g/"),
            ("?y", "http://a/b/c/d;p?y"),
            ("g?y", "http://a/b/c/g?y"),
            ("#s", "http://a/b/c/d;p?q"),
            ("g#s", "http://a/b/c/g"),
            (";x", "http://a/b/c/;x"),
            ("", "http://a/b/c/d;p?q"),
            (".", "http://a/b/c/"),
            ("./", "http://a/b/c/"),
            ("..", "http://a/b/"),
            ("../", "http://a/b/"),
            ("../g", "http://a/b/g"),
            ("../..", "http://a/"),
            ("../../g", "http://a/g"),
            ("../../../g", "http://a/g"),
            ("/./g", "http://a/g"),
            ("/../g", "http://a/g"),
            ("g.", "http://a/b/c/g."),
            ("..g", "http://a/b/c/..g"),
            ("./../g", "http://a/b/g"),
            ("g/./h", "http://a/b/c/g/h"),
            ("g/../h", "http://a/b/c/h"),
            ("https://x/y", "https://x/y"),
        ] {
            assert_eq!(join(base, r), want, "reference {r:?}");
        }
    }

    #[test]
    fn refused() {
        for s in [
            "ftp://a/b",
            "file:///etc/passwd",
            "http://user:secret@a/",
            "http:///nohost",
            "javascript:alert(1)",
            "http://a b/",
            "http://a:99999/",
            "",
        ] {
            assert!(Url::parse(s).is_none(), "{s}");
        }
        let base = Url::parse("https://a/b");
        assert!(base.and_then(|b| b.join("file:///etc/passwd")).is_none());
    }

    #[test]
    fn ports_and_origins() {
        let u = Url::parse("HTTP://Books.Example:8080/opds?x=1#f");
        assert_eq!(
            u.as_ref().map(Url::to_string).as_deref(),
            Some("http://books.example:8080/opds?x=1")
        );
        assert_eq!(
            u.map(|u| u.origin()),
            Some(("http".into(), "books.example".into(), 8080))
        );
        let v6 = Url::parse("http://[fd00::5]:2/x");
        assert_eq!(v6.as_ref().map(Url::is_local), Some(true));
    }

    #[test]
    fn local_hosts() {
        for h in [
            "localhost",
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.9",
            "172.20.0.1",
            "nas.local",
            "[::1]",
            "[fe80::1]",
        ] {
            assert!(is_local_host(h), "{h}");
        }
        for h in [
            "example.org",
            "8.8.8.8",
            "172.32.0.1",
            "[2001:db8::1]",
            "local.example",
        ] {
            assert!(!is_local_host(h), "{h}");
        }
    }

    #[test]
    fn query_values() {
        assert_eq!(
            encode_query_value("war & peace/ü"),
            "war%20%26%20peace%2F%C3%BC"
        );
    }
}
