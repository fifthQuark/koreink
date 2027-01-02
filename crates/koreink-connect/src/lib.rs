// SPDX-License-Identifier: MIT OR Apache-2.0
//! The KDE Connect protocol, as far as `koreink-connect` needs it (docs/22): packets, identity,
//! pairing and its code, and the paired devices kept on disk. Written from the facts in
//! docs/22, never from KDE's GPL sources.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

pub mod input;
pub mod phone;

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
    pub const SHARE: &str = "kdeconnect.share.request";
    pub const SHARE_UPDATE: &str = "kdeconnect.share.request.update";
    pub const NOTIFICATION: &str = "kdeconnect.notification";
    pub const NOTIFICATION_REQUEST: &str = "kdeconnect.notification.request";
    pub const NOTIFICATION_ACTION: &str = "kdeconnect.notification.action";
    pub const NOTIFICATION_REPLY: &str = "kdeconnect.notification.reply";
    pub const TELEPHONY: &str = "kdeconnect.telephony";
    pub const TELEPHONY_MUTE: &str = "kdeconnect.telephony.request_mute";
    pub const SMS_MESSAGES: &str = "kdeconnect.sms.messages";
    pub const SMS_REQUEST: &str = "kdeconnect.sms.request";
    pub const SMS_REQUEST_CONVERSATIONS: &str = "kdeconnect.sms.request_conversations";
    pub const SMS_REQUEST_CONVERSATION: &str = "kdeconnect.sms.request_conversation";
    pub const CONTACTS_REQUEST_TIMES: &str = "kdeconnect.contacts.request_all_uids_timestamps";
    pub const CONTACTS_REQUEST_CARDS: &str = "kdeconnect.contacts.request_vcards_by_uid";
    pub const CONTACTS_TIMES: &str = "kdeconnect.contacts.response_uids_timestamps";
    pub const CONTACTS_CARDS: &str = "kdeconnect.contacts.response_vcards";
    pub const CLIPBOARD: &str = "kdeconnect.clipboard";
    pub const CLIPBOARD_CONNECT: &str = "kdeconnect.clipboard.connect";
    pub const RUNCOMMAND: &str = "kdeconnect.runcommand";
    pub const RUNCOMMAND_REQUEST: &str = "kdeconnect.runcommand.request";
    pub const LOCK: &str = "kdeconnect.lock";
    pub const LOCK_REQUEST: &str = "kdeconnect.lock.request";
    pub const FIND: &str = "kdeconnect.findmyphone.request";
    pub const CONNECTIVITY: &str = "kdeconnect.connectivity_report";
    pub const MOUSEPAD_REQUEST: &str = "kdeconnect.mousepad.request";
    pub const MOUSEPAD_ECHO: &str = "kdeconnect.mousepad.echo";
    pub const MOUSEPAD_KEYBOARDSTATE: &str = "kdeconnect.mousepad.keyboardstate";
    pub const PRESENTER: &str = "kdeconnect.presenter";
}

/// What Kore Ink takes (docs/22 "Order of work", 1 to 5). A phone sends only what is listed.
pub const INCOMING: [&str; 22] = [
    kind::PING,
    kind::BATTERY,
    kind::BATTERY_REQUEST,
    kind::SHARE,
    kind::SHARE_UPDATE,
    kind::NOTIFICATION,
    kind::NOTIFICATION_REQUEST,
    kind::TELEPHONY,
    kind::SMS_MESSAGES,
    kind::CONTACTS_TIMES,
    kind::CONTACTS_CARDS,
    kind::CLIPBOARD,
    kind::CLIPBOARD_CONNECT,
    kind::RUNCOMMAND,
    kind::RUNCOMMAND_REQUEST,
    kind::LOCK_REQUEST,
    kind::FIND,
    kind::CONNECTIVITY,
    kind::MOUSEPAD_REQUEST,
    kind::MOUSEPAD_ECHO,
    kind::MOUSEPAD_KEYBOARDSTATE,
    kind::PRESENTER,
];
/// What Kore Ink sends.
pub const OUTGOING: [&str; 24] = [
    kind::PING,
    kind::BATTERY,
    kind::BATTERY_REQUEST,
    kind::SHARE,
    kind::NOTIFICATION,
    kind::NOTIFICATION_REQUEST,
    kind::NOTIFICATION_ACTION,
    kind::NOTIFICATION_REPLY,
    kind::TELEPHONY_MUTE,
    kind::SMS_REQUEST,
    kind::SMS_REQUEST_CONVERSATIONS,
    kind::SMS_REQUEST_CONVERSATION,
    kind::CONTACTS_REQUEST_TIMES,
    kind::CONTACTS_REQUEST_CARDS,
    kind::CLIPBOARD,
    kind::RUNCOMMAND,
    kind::RUNCOMMAND_REQUEST,
    kind::LOCK,
    kind::LOCK_REQUEST,
    kind::FIND,
    kind::MOUSEPAD_REQUEST,
    kind::MOUSEPAD_ECHO,
    kind::MOUSEPAD_KEYBOARDSTATE,
    kind::PRESENTER,
];

/// Ports a file is offered on, one connection each (docs/22).
pub const PAYLOAD_PORTS: std::ops::RangeInclusive<u16> = 1739..=1764;
/// The longest a file offer waits for the other side to connect.
pub const PAYLOAD_WAIT_SECS: u64 = 60;
/// Progress goes to the shell at most this often (docs/22).
pub const PROGRESS_SECS: u64 = 2;

/// A file that comes with a packet: its size, and the port the sender offers it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payload {
    pub size: u64,
    pub port: u16,
}

/// One packet: its type and body, and a file's size and port when one comes with it. The `id`
/// field is sent and never read.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub kind: String,
    pub body: Map<String, Value>,
    pub payload: Option<Payload>,
}

impl Packet {
    pub fn new(kind: &str, body: Value) -> Packet {
        Packet {
            kind: kind.to_owned(),
            body: body.as_object().cloned().unwrap_or_default(),
            payload: None,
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
        // A size of -1 (unknown) or a port outside the file ports is no file.
        let payload = v
            .get("payloadSize")
            .and_then(Value::as_u64)
            .zip(
                v.get("payloadTransferInfo")
                    .and_then(|i| i.get("port"))
                    .and_then(Value::as_u64)
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|p| PAYLOAD_PORTS.contains(p)),
            )
            .map(|(size, port)| Payload { size, port });
        Some(Packet {
            kind: kind.to_owned(),
            body,
            payload,
        })
    }

    /// The line to send, with its newline.
    pub fn line(&self, now_ms: u64) -> Vec<u8> {
        let mut v = json!({"id": now_ms, "type": self.kind, "body": self.body});
        if let (Some(p), Some(o)) = (self.payload, v.as_object_mut()) {
            o.insert("payloadSize".into(), Value::from(p.size));
            o.insert("payloadTransferInfo".into(), json!({"port": p.port}));
        }
        let mut s = v.to_string();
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

/// What a share request brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Share {
    /// A web address: only `http` and `https` are opened.
    Url(String),
    /// Text for the clipboard, at most 64 KiB.
    Text(String),
    /// A file, named safely for this device.
    File { name: String, payload: Payload },
}

/// Read a share request. A file name is made safe; anything else is `None`.
pub fn share_from(p: &Packet) -> Option<Share> {
    if p.kind != kind::SHARE {
        return None;
    }
    if let Some(name) = p.body.get("filename").and_then(Value::as_str) {
        return Some(Share::File {
            name: safe_file_name(name)?,
            payload: p.payload?,
        });
    }
    if let Some(url) = p.body.get("url").and_then(Value::as_str) {
        let url = url.trim();
        let web = url.starts_with("https://") || url.starts_with("http://"); // text-check: not for people
        return (web && url.len() <= 8192 && !url.chars().any(char::is_control))
            .then(|| Share::Url(url.to_owned()));
    }
    let text = p.body.get("text").and_then(Value::as_str)?;
    (text.len() <= 64 * 1024).then(|| Share::Text(text.to_owned()))
}

/// A share request for a file, with its size and the port it is offered on.
pub fn share_file(name: &str, size: u64, port: u16) -> Packet {
    let mut p = Packet::new(kind::SHARE, json!({"filename": name}));
    p.payload = Some(Payload { size, port });
    p
}

/// A file name that is safe to write: the last part of what was sent, without control
/// characters, leading dots or spaces, at most 200 bytes, the extension kept. `None` if nothing
/// is left.
pub fn safe_file_name(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    let clean = clean
        .trim()
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' ']);
    if clean.is_empty() {
        return None;
    }
    if clean.len() <= 200 {
        return Some(clean.to_owned());
    }
    let (stem, ext) = split_ext(clean);
    let room = 200usize.saturating_sub(ext.len());
    let mut cut = room.min(stem.len());
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    Some(format!("{}{ext}", &stem[..cut])) // text-check: not for people
}

/// `("book", ".epub")`; a name without an extension has an empty one.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 10 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// True for the files a reader opens: they go to the book folder (docs/22).
pub fn is_book(name: &str) -> bool {
    let ext = split_ext(name)
        .1
        .trim_start_matches('.')
        .to_ascii_lowercase();
    [
        "epub", "pdf", "cbz", "cbr", "cb7", "cbt", "djvu", "djv", "fb2", "mobi", "azw", "azw3",
        "txt", "rtf", "doc", "docx", "odt", "chm", "xps", "oxps", "md",
    ]
    .contains(&ext.as_str())
}

/// `name` in `dir`, or "name (2).ext" and on when that is taken.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = split_ext(name);
    (2..10_000)
        .map(|n| dir.join(format!("{stem} ({n}){ext}"))) // text-check: not for people
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// A computer's commands from a `kdeconnect.runcommand` packet: key and name, at most 32.
pub fn commands_from(p: &Packet) -> Vec<(String, String)> {
    let Some(text) = p.body.get("commandList").and_then(Value::as_str) else {
        return Vec::new();
    };
    let Ok(Value::Object(list)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|(k, v)| {
            let name = v.get("name")?.as_str()?;
            Some((phone::clean(k, 64), phone::clean(name, 60)))
        })
        .filter(|(k, n)| !k.is_empty() && !n.is_empty())
        .take(32)
        .collect()
}

/// The strongest mobile signal in a connectivity report: its kind and strength, 0 to 4.
pub fn signal_from(p: &Packet) -> Option<(String, u8)> {
    let all = p.body.get("signalStrengths")?.as_object()?;
    all.values()
        .filter_map(|s| {
            let kind = phone::clean(s.get("networkType")?.as_str()?, 16);
            let n = s.get("signalStrength")?.as_u64()?.min(4);
            Some((kind, u8::try_from(n).ok()?))
        })
        .max_by_key(|(_, n)| *n)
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
    fn payloads_round_trip() {
        let p = share_file("a.epub", 1234, 1739);
        let back = Packet::parse(p.line(1).strip_suffix(b"\n").unwrap()).unwrap();
        assert_eq!(
            back.payload,
            Some(Payload {
                size: 1234,
                port: 1739
            })
        );
        assert_eq!(
            share_from(&back),
            Some(Share::File {
                name: "a.epub".into(),
                payload: Payload {
                    size: 1234,
                    port: 1739
                }
            })
        );
        // No file when the port is not a file port, or the size is unknown.
        let line = br#"{"id":1,"type":"kdeconnect.share.request","body":{"filename":"a"},"payloadSize":5,"payloadTransferInfo":{"port":22}}"#;
        assert_eq!(share_from(&Packet::parse(line).unwrap()), None);
        let line = br#"{"id":1,"type":"kdeconnect.share.request","body":{"filename":"a"},"payloadSize":-1,"payloadTransferInfo":{"port":1740}}"#;
        assert_eq!(share_from(&Packet::parse(line).unwrap()), None);
    }

    #[test]
    fn shares() {
        let url = Packet::new(kind::SHARE, json!({"url": "https://example.org/a"}));
        assert_eq!(
            share_from(&url),
            Some(Share::Url("https://example.org/a".into()))
        );
        let bad = Packet::new(kind::SHARE, json!({"url": "file:///etc/passwd"}));
        assert_eq!(share_from(&bad), None);
        let text = Packet::new(kind::SHARE, json!({"text": "hello"}));
        assert_eq!(share_from(&text), Some(Share::Text("hello".into())));
    }

    #[test]
    fn file_names() {
        assert_eq!(
            safe_file_name("../../etc/passwd").as_deref(),
            Some("passwd")
        );
        assert_eq!(
            safe_file_name("C:\\x\\book.epub").as_deref(),
            Some("book.epub")
        );
        assert_eq!(safe_file_name(".hidden").as_deref(), Some("hidden"));
        assert_eq!(safe_file_name("a\nb.pdf").as_deref(), Some("ab.pdf"));
        assert_eq!(safe_file_name(".."), None);
        assert_eq!(safe_file_name("   "), None);
        let long = format!("{}.epub", "א".repeat(300));
        let cut = safe_file_name(&long).unwrap();
        assert!(cut.len() <= 200 && cut.ends_with(".epub"));
        assert!(is_book("X.EPUB") && is_book("a.cbz") && !is_book("a.jpg") && !is_book("epub"));
        let dir = std::env::temp_dir().join(format!("kc-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.epub"), b"").unwrap();
        assert_eq!(free_name(&dir, "a.epub"), dir.join("a (2).epub"));
        assert_eq!(free_name(&dir, "b.epub"), dir.join("b.epub"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn commands_and_signal() {
        let p = Packet::new(
            kind::RUNCOMMAND,
            json!({"commandList": "{\"a1\":{\"name\":\"Lock Screen\",\"command\":\"loginctl lock-session\"}}"}),
        );
        assert_eq!(
            commands_from(&p),
            vec![("a1".to_owned(), "Lock Screen".to_owned())]
        );
        let bad = Packet::new(kind::RUNCOMMAND, json!({"commandList": "not json"}));
        assert!(commands_from(&bad).is_empty());
        let s = Packet::new(
            kind::CONNECTIVITY,
            json!({"signalStrengths": {"1": {"networkType": "4G", "signalStrength": 3},
                                        "2": {"networkType": "3G", "signalStrength": 9}}}),
        );
        assert_eq!(signal_from(&s), Some(("3G".to_owned(), 4)));
    }

    #[test]
    fn capabilities_cover_what_is_handled() {
        for k in [
            kind::NOTIFICATION,
            kind::TELEPHONY,
            kind::SMS_MESSAGES,
            kind::CONTACTS_CARDS,
            kind::SHARE,
            kind::CLIPBOARD,
            kind::RUNCOMMAND_REQUEST,
            kind::LOCK_REQUEST,
            kind::FIND,
            kind::MOUSEPAD_REQUEST,
            kind::PRESENTER,
        ] {
            assert!(INCOMING.contains(&k), "{k}");
        }
        for k in [
            kind::SMS_REQUEST,
            kind::CONTACTS_REQUEST_TIMES,
            kind::TELEPHONY_MUTE,
            kind::FIND,
        ] {
            assert!(OUTGOING.contains(&k), "{k}");
        }
    }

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
