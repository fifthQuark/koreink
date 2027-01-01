// SPDX-License-Identifier: MIT OR Apache-2.0
//! The KDE Connect protocol, as far as `koreink-connect` needs it (docs/22): packets, identity,
//! pairing and its code, and the paired devices kept on disk. Written from the facts in
//! docs/22, never from KDE's GPL sources.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// The protocol version Kore Ink speaks. KDE refuses older ones.
pub const PROTOCOL_VERSION: u64 = 8;
/// The UDP port every device listens on, and the first TCP port tried.
pub const UDP_PORT: u16 = 1716;
/// TCP ports for the packet connection.
pub const TCP_PORTS: std::ops::RangeInclusive<u16> = 1716..=1764;
/// The longest line read: packets are small, and files come on their own connections.
pub const MAX_LINE: usize = 512 * 1024;
/// A pair request waits this long for an answer.
pub const PAIR_WAIT_SECS: u64 = 30;
/// A pair request's time may differ from ours by this much.
pub const PAIR_CLOCK_SECS: u64 = 30 * 60;

/// Packet types, as KDE names them.
pub mod kind {
    pub const IDENTITY: &str = "kdeconnect.identity";
    pub const PAIR: &str = "kdeconnect.pair";
    pub const PING: &str = "kdeconnect.ping";
    pub const BATTERY: &str = "kdeconnect.battery";
    pub const BATTERY_REQUEST: &str = "kdeconnect.battery.request";
}

/// What Kore Ink takes and sends in this part (docs/22 "Order of work", 1).
pub const INCOMING: [&str; 3] = [kind::PING, kind::BATTERY, kind::BATTERY_REQUEST];
/// What Kore Ink sends.
pub const OUTGOING: [&str; 3] = [kind::PING, kind::BATTERY, kind::BATTERY_REQUEST];

/// One packet: its type and body. The `id` field is sent and never read.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub kind: String,
    pub body: Map<String, Value>,
}

impl Packet {
    pub fn new(kind: &str, body: Value) -> Packet {
        Packet {
            kind: kind.to_owned(),
            body: body.as_object().cloned().unwrap_or_default(),
        }
    }

    /// Read one line. Anything that is not a packet is `None`, never an error that stops.
    pub fn parse(line: &[u8]) -> Option<Packet> {
        if line.len() > MAX_LINE {
            return None;
        }
        let v: Value = serde_json::from_slice(line).ok()?;
        let kind = v.get("type")?.as_str()?;
        if kind.len() > 128 || !kind.starts_with("kdeconnect.") {
            return None;
        }
        let body = v.get("body")?.as_object()?.clone();
        Some(Packet {
            kind: kind.to_owned(),
            body,
        })
    }

    /// The line to send, with its newline.
    pub fn line(&self, now_ms: u64) -> Vec<u8> {
        let mut s = json!({"id": now_ms, "type": self.kind, "body": self.body}).to_string();
        s.push('\n');
        s.into_bytes()
    }
}

/// A device ID as KDE makes them: 32 to 38 letters, digits and `_`.
pub fn valid_device_id(id: &str) -> bool {
    (32..=38).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// A device's name as shown: at most 32 characters, no punctuation or control characters, as
/// KDE asks. Empty when nothing is left.
pub fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !"\"',;:.!?()[]<>\\/{}".contains(*c))
        .take(32)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// An address typed by hand: an IP address, or a host name of letters, digits, dots and dashes.
pub fn valid_address(a: &str) -> bool {
    if a.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    !a.is_empty()
        && a.len() <= 253
        && !a.starts_with(['.', '-'])
        && a.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && a.chars().any(|c| c.is_ascii_alphabetic())
}

/// The kinds of device KDE knows.
pub fn valid_type(t: &str) -> bool {
    ["desktop", "laptop", "phone", "tablet", "tv"].contains(&t)
}

/// Someone else's identity, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub device_type: String,
    pub tcp_port: Option<u16>,
}

/// Read an identity packet. A version below 8 is refused, as KDE does.
pub fn identity_from(p: &Packet) -> Option<Identity> {
    if p.kind != kind::IDENTITY {
        return None;
    }
    let id = p.body.get("deviceId")?.as_str()?;
    if !valid_device_id(id) {
        return None;
    }
    if p.body.get("protocolVersion")?.as_u64()? < PROTOCOL_VERSION {
        return None;
    }
    let name = clean_name(p.body.get("deviceName")?.as_str()?);
    if name.is_empty() {
        return None;
    }
    let device_type = p
        .body
        .get("deviceType")
        .and_then(Value::as_str)
        .filter(|t| valid_type(t))
        .unwrap_or("desktop")
        .to_owned();
    let tcp_port = p
        .body
        .get("tcpPort")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok())
        .filter(|n| TCP_PORTS.contains(n));
    Some(Identity {
        id: id.to_owned(),
        name,
        device_type,
        tcp_port,
    })
}

/// This device's identity packet. Kore Ink is a tablet; tests and pictures can be another type.
pub fn identity(id: &str, name: &str, device_type: &str, tcp_port: Option<u16>) -> Packet {
    let device_type = if valid_type(device_type) {
        device_type
    } else {
        "tablet"
    };
    let mut body = json!({
        "deviceId": id,
        "deviceName": clean_name(name),
        "deviceType": device_type,
        "protocolVersion": PROTOCOL_VERSION,
        "incomingCapabilities": INCOMING,
        "outgoingCapabilities": OUTGOING,
    });
    if let (Some(port), Some(o)) = (tcp_port, body.as_object_mut()) {
        o.insert("tcpPort".into(), Value::from(port));
    }
    Packet::new(kind::IDENTITY, body)
}

/// What a pair packet says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    /// A request, or the answer yes to ours, with the request's time when it has one.
    Yes(Option<u64>),
    /// Declined, or unpaired.
    No,
}

pub fn pair_from(p: &Packet) -> Option<Pair> {
    if p.kind != kind::PAIR {
        return None;
    }
    if p.body.get("pair")?.as_bool()? {
        Some(Pair::Yes(p.body.get("timestamp").and_then(Value::as_u64)))
    } else {
        Some(Pair::No)
    }
}

/// A request's time is close enough to ours.
pub fn pair_time_ok(theirs: u64, now: u64) -> bool {
    theirs.abs_diff(now) <= PAIR_CLOCK_SECS
}

/// The 8-character code both sides show: the first 8 hexadecimal digits of SHA-256 over the
/// larger of the two public keys, then the smaller, then the request's time in decimal, in
/// capitals. The keys are the certificates' SubjectPublicKeyInfo, as DER.
pub fn pair_code(mine: &[u8], theirs: &[u8], timestamp: u64) -> String {
    let (a, b) = if mine >= theirs {
        (mine, theirs)
    } else {
        (theirs, mine)
    };
    let mut h = Sha256::new();
    h.update(a);
    h.update(b);
    h.update(timestamp.to_string().as_bytes());
    h.finalize()
        .iter()
        .take(4)
        .map(|b| format!("{b:02X}")) // text-check: not for people (hex)
        .collect()
}

/// One DER element: (tag, the whole element, its contents).
fn der(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *input.first()?;
    let first = *input.get(1)?;
    let (len, head) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | usize::from(*input.get(2 + i)?);
        }
        (len, 2 + n)
    };
    let end = head.checked_add(len)?;
    Some((tag, input.get(..end)?, input.get(head..end)?))
}

/// The SubjectPublicKeyInfo of an X.509 certificate in DER, whole.
pub fn public_key_of(cert: &[u8]) -> Option<&[u8]> {
    let (_, _, certificate) = der(cert)?;
    let (_, _, tbs) = der(certificate)?;
    let mut rest = tbs;
    let mut fields = Vec::new();
    while !rest.is_empty() {
        let (tag, whole, _) = der(rest)?;
        fields.push((tag, whole));
        rest = rest.get(whole.len()..)?;
    }
    // [0] version is optional; then serial, signature, issuer, validity, subject, key.
    let skip = usize::from(fields.first()?.0 == 0xa0);
    let (tag, key) = *fields.get(skip + 5)?;
    (tag == 0x30).then_some(key)
}

/// The paired devices and this device's own key, in the person's home folder.
#[derive(Debug, Clone)]
pub struct Store {
    pub dir: PathBuf,
}

/// A paired device, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub id: String,
    pub name: String,
    pub device_type: String,
    /// Its certificate, DER.
    pub cert: Vec<u8>,
}

impl Store {
    pub fn new(dir: &Path) -> Store {
        Store {
            dir: dir.to_owned(),
        }
    }

    fn trusted(&self) -> PathBuf {
        self.dir.join("trusted")
    }

    /// Every paired device.
    pub fn paired(&self) -> Vec<Known> {
        let Ok(entries) = std::fs::read_dir(self.trusted()) else {
            return Vec::new();
        };
        let mut out: Vec<Known> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let id = path.file_stem()?.to_str()?.to_owned();
                if path.extension()? != "toml" || !valid_device_id(&id) {
                    return None;
                }
                self.get(&id)
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn get(&self, id: &str) -> Option<Known> {
        if !valid_device_id(id) {
            return None;
        }
        let text = std::fs::read_to_string(self.trusted().join(format!("{id}.toml"))).ok()?; // text-check: not for people (a file name)
        let doc: toml_edit::DocumentMut = text.parse().ok()?;
        let cert = std::fs::read(self.trusted().join(format!("{id}.der"))).ok()?; // text-check: not for people (a file name)
        Some(Known {
            id: id.to_owned(),
            name: clean_name(doc.get("name")?.as_str()?),
            device_type: doc
                .get("type")
                .and_then(toml_edit::Item::as_str)
                .filter(|t| valid_type(t))
                .unwrap_or("desktop")
                .to_owned(),
            cert,
        })
    }

    pub fn trust(&self, k: &Known) -> std::io::Result<()> {
        if !valid_device_id(&k.id) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        std::fs::create_dir_all(self.trusted())?;
        let mut doc = toml_edit::DocumentMut::new();
        doc["name"] = toml_edit::value(clean_name(&k.name));
        doc["type"] = toml_edit::value(k.device_type.clone());
        std::fs::write(self.trusted().join(format!("{}.der", k.id)), &k.cert)?; // text-check: not for people (a file name)
        let file = format!("{}.toml", k.id); // text-check: not for people (a file name)
        std::fs::write(self.trusted().join(file), doc.to_string())
    }

    pub fn forget(&self, id: &str) {
        if valid_device_id(id) {
            for ext in ["toml", "der"] {
                let _ = std::fs::remove_file(self.trusted().join(format!("{id}.{ext}"))); // text-check: not for people (a file name)
            }
        }
    }
}

/// This device's charge, from the kernel's power supply folders: percent and charging.
pub fn battery(sys: &Path) -> Option<(u8, bool)> {
    std::fs::read_dir(sys).ok()?.flatten().find_map(|e| {
        let d = e.path();
        let kind = std::fs::read_to_string(d.join("type")).ok()?;
        if kind.trim() != "Battery" {
            return None;
        }
        let pct: u8 = std::fs::read_to_string(d.join("capacity"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        let status = std::fs::read_to_string(d.join("status")).unwrap_or_default();
        Some((pct.min(100), matches!(status.trim(), "Charging" | "Full")))
    })
}

/// The battery packet for this device.
pub fn battery_packet(charge: u8, charging: bool) -> Packet {
    Packet::new(
        kind::BATTERY,
        json!({"currentCharge": charge, "isCharging": charging, "thresholdEvent": u8::from(charge <= 15 && !charging)}),
    )
}

/// A peer's battery packet: percent, charging, and whether it says it is low.
pub fn battery_from(p: &Packet) -> Option<(u8, bool, bool)> {
    if p.kind != kind::BATTERY {
        return None;
    }
    let charge = p.body.get("currentCharge")?.as_i64()?;
    let charge = u8::try_from(charge.clamp(0, 100)).ok()?;
    let charging = p
        .body
        .get("isCharging")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let low = p
        .body
        .get("thresholdEvent")
        .and_then(Value::as_i64)
        .is_some_and(|t| t == 1);
    Some((charge, charging, low))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6";

    #[test]
    fn addresses() {
        for a in ["192.168.1.20", "fe80::1", "laptop.local", "my-pc"] {
            assert!(valid_address(a), "{a}");
        }
        for a in ["", "192.168.1", "a b", "-x", "x/y", "1.2.3.4:80"] {
            assert!(!valid_address(a), "{a}");
        }
    }

    #[test]
    fn identities_read_back() {
        let p = identity(ID, "Go Color 7", "tablet", Some(1716));
        let back = Packet::parse(&p.line(1)).unwrap();
        let i = identity_from(&back).unwrap();
        assert_eq!(i.id, ID);
        assert_eq!(i.name, "Go Color 7");
        assert_eq!(i.device_type, "tablet");
        assert_eq!(i.tcp_port, Some(1716));
    }

    #[test]
    fn bad_identities_are_ignored() {
        let mut p = identity(ID, "x", "tablet", None);
        p.body.insert("protocolVersion".into(), Value::from(7));
        assert_eq!(identity_from(&p), None);
        let mut p = identity("short", "x", "tablet", None);
        assert_eq!(identity_from(&p), None);
        p = identity(ID, "...", "tablet", None);
        assert_eq!(identity_from(&p), None);
        assert_eq!(Packet::parse(b"not json"), None);
        assert_eq!(Packet::parse(br#"{"type":"other","body":{}}"#), None);
        assert_eq!(Packet::parse(&vec![b' '; MAX_LINE + 1]), None);
        let mut p = identity(ID, "x", "tablet", Some(80));
        p.body.insert("deviceType".into(), Value::from("toaster"));
        let i = identity_from(&p).unwrap();
        assert_eq!((i.device_type.as_str(), i.tcp_port), ("desktop", None));
    }

    #[test]
    fn names_lose_punctuation_and_length() {
        assert_eq!(clean_name("Dana's \"Pixel\"!"), "Danas Pixel");
        assert_eq!(clean_name(&"a".repeat(40)).len(), 32);
    }

    #[test]
    fn pairing() {
        let p = Packet::new(
            kind::PAIR,
            json!({"pair": true, "timestamp": 1_798_796_400u64}),
        );
        assert_eq!(pair_from(&p), Some(Pair::Yes(Some(1_798_796_400))));
        let p = Packet::new(kind::PAIR, json!({"pair": false}));
        assert_eq!(pair_from(&p), Some(Pair::No));
        assert!(pair_time_ok(1000, 1000 + 1800));
        assert!(!pair_time_ok(1000, 1000 + 1801));
    }

    #[test]
    fn the_code_is_the_same_on_both_sides() {
        let a = b"\x30\x05first";
        let b = b"\x30\x05other";
        let one = pair_code(a, b, 1_798_796_400);
        assert_eq!(one, pair_code(b, a, 1_798_796_400));
        assert_eq!(one.len(), 8);
        assert!(
            one.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
        );
        assert_ne!(one, pair_code(a, b, 1_798_796_401));
        // SHA-256 of "other", "first", "1" (the larger key first), by hand.
        let mut h = Sha256::new();
        h.update(b);
        h.update(a);
        h.update(b"1");
        let want: String = h.finalize()[..4]
            .iter()
            .map(|x| format!("{x:02X}"))
            .collect();
        assert_eq!(pair_code(a, b, 1), want);
    }

    #[test]
    fn public_key_from_a_certificate() {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384).unwrap();
        let cert = rcgen::CertificateParams::new(vec!["x".into()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let spki = public_key_of(cert.der()).unwrap();
        assert_eq!(
            spki,
            rcgen::PublicKeyData::subject_public_key_info(&key).as_slice()
        );
        assert_eq!(public_key_of(b"\x30\x03\x02\x01\x00"), None);
        assert_eq!(public_key_of(b""), None);
    }

    #[test]
    fn store_keeps_paired_devices() {
        let dir = std::env::temp_dir().join(format!("koreink-connect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Store::new(&dir);
        let k = Known {
            id: ID.into(),
            name: "Pixel".into(),
            device_type: "phone".into(),
            cert: vec![1, 2, 3],
        };
        s.trust(&k).unwrap();
        assert_eq!(s.paired(), vec![k.clone()]);
        s.forget(ID);
        assert!(s.paired().is_empty());
        assert!(
            s.trust(&Known {
                id: "../x".into(),
                ..k
            })
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batteries() {
        let p = battery_packet(12, false);
        assert_eq!(battery_from(&p), Some((12, false, true)));
        let p = Packet::new(
            kind::BATTERY,
            json!({"currentCharge": 140, "isCharging": true}),
        );
        assert_eq!(battery_from(&p), Some((100, true, false)));
    }
}
