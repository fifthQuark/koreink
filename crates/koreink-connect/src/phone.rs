// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a phone shares besides files (docs/22, part 3): its notifications, calls, text messages
//! and contacts. Every field read here comes from another device, so each is checked, cut to a
//! size and stripped of control characters before the shell sees it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{Packet, kind, valid_device_id};

/// Text from another device: no control characters but new lines, at most `max` characters.
pub fn clean(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn text(v: &Value, key: &str, max: usize) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .map(|s| clean(s, max))
        .unwrap_or_default()
}

/// One of the phone's notifications, or word that it went away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// The phone's key for it, used to dismiss it or press its buttons.
    pub key: String,
    /// True when the phone took it away.
    pub gone: bool,
    pub app: String,
    pub title: String,
    pub text: String,
    /// Its buttons, as the phone names them.
    pub actions: Vec<String>,
    /// Set when it can be answered with text (a chat app's message).
    pub reply: Option<String>,
    /// Only for the list: the phone did not make a sound for it.
    pub silent: bool,
    /// The person can dismiss it.
    pub clearable: bool,
}

/// Read a `kdeconnect.notification` packet.
pub fn notice_from(p: &Packet) -> Option<Notice> {
    if p.kind != kind::NOTIFICATION {
        return None;
    }
    let b = Value::Object(p.body.clone());
    let key = text(&b, "id", 256);
    if key.is_empty() {
        return None;
    }
    let gone = b.get("isCancel").and_then(Value::as_bool).unwrap_or(false);
    let actions = b
        .get("actions")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| clean(s, 40))
                .filter(|s| !s.is_empty())
                .take(3)
                .collect()
        })
        .unwrap_or_default();
    let reply = Some(text(&b, "requestReplyId", 64)).filter(|r| !r.is_empty());
    let mut title = text(&b, "title", 200);
    let mut body = text(&b, "text", 2000);
    if title.is_empty() && body.is_empty() {
        // Older phones send only a ticker: "Title: text".
        body = text(&b, "ticker", 2000);
    }
    if title.is_empty() {
        title = text(&b, "appName", 100);
    }
    Some(Notice {
        key,
        gone,
        app: text(&b, "appName", 100),
        title,
        text: body,
        actions,
        reply,
        silent: b.get("silent").and_then(Value::as_bool).unwrap_or(false),
        clearable: b
            .get("isClearable")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

/// One of this device's notifications, for a phone.
pub fn notice_packet(key: &str, app: &str, title: &str, text: &str, now_ms: u64) -> Packet {
    Packet::new(
        kind::NOTIFICATION,
        json!({
            "id": key, "appName": app, "title": title, "text": text,
            "ticker": format!("{title}: {text}"), // text-check: not for people (KDE's own form)
            "isClearable": true, "time": now_ms.to_string(), "silent": false,
        }),
    )
}

/// Dismiss one of the phone's notifications on the phone.
pub fn dismiss(key: &str) -> Packet {
    Packet::new(kind::NOTIFICATION_REQUEST, json!({"cancel": key}))
}

/// Ask for every notification the phone shows now.
pub fn ask_notices() -> Packet {
    Packet::new(kind::NOTIFICATION_REQUEST, json!({"request": true}))
}

/// Press one of a notification's buttons on the phone.
pub fn action(key: &str, name: &str) -> Packet {
    Packet::new(
        kind::NOTIFICATION_ACTION,
        json!({"key": key, "action": name}),
    )
}

/// Answer a notification with text.
pub fn reply(reply_id: &str, message: &str) -> Packet {
    Packet::new(
        kind::NOTIFICATION_REPLY,
        json!({"requestReplyId": reply_id, "message": message}),
    )
}

/// What a call did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallEvent {
    Ringing,
    Talking,
    Missed,
    /// The ringing or the call ended.
    Ended,
}

/// A call on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub event: CallEvent,
    /// The phone's name for the caller, if it knows one.
    pub contact: String,
    pub number: String,
}

/// Read a `kdeconnect.telephony` packet. Text message events, which old phones send here, are
/// left to Messages.
pub fn call_from(p: &Packet) -> Option<Call> {
    if p.kind != kind::TELEPHONY {
        return None;
    }
    let b = Value::Object(p.body.clone());
    let cancel = b.get("isCancel").and_then(Value::as_bool).unwrap_or(false);
    let event = match b.get("event").and_then(Value::as_str)? {
        _ if cancel => CallEvent::Ended,
        "ringing" => CallEvent::Ringing,
        "talking" => CallEvent::Talking,
        "missedCall" => CallEvent::Missed,
        _ => return None,
    };
    Some(Call {
        event,
        contact: text(&b, "contactName", 100),
        number: phone_number(&text(&b, "phoneNumber", 64)),
    })
}

/// Silence the phone's ringing.
pub fn mute() -> Packet {
    Packet::new(kind::TELEPHONY_MUTE, json!({}))
}

/// A phone number as shown: digits, `+`, spaces, dashes and brackets only.
pub fn phone_number(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_digit() || " +-()#*".contains(*c))
        .take(32)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The last 9 digits, so "+972 50-123 4567" and "050 1234567" match.
pub fn number_key(s: &str) -> String {
    let digits: Vec<char> = s.chars().filter(char::is_ascii_digit).collect();
    let from = digits.len().saturating_sub(9);
    digits
        .get(from..)
        .map(|d| d.iter().collect())
        .unwrap_or_default()
}

/// One text message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The phone's number for the conversation.
    pub thread: i64,
    /// The message's own number on the phone.
    pub id: i64,
    /// Everyone in the conversation but the phone's owner.
    pub addresses: Vec<String>,
    pub body: String,
    /// Milliseconds since 1970.
    pub date: i64,
    /// Sent from the phone, not received.
    pub sent: bool,
    pub read: bool,
    /// How many pictures or other files it carries.
    pub attachments: usize,
}

fn int(v: &Value, key: &str) -> Option<i64> {
    let x = v.get(key)?;
    x.as_i64()
        .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
}

/// Read the messages in a `kdeconnect.sms.messages` packet, at most 500.
pub fn messages_from(p: &Packet) -> Vec<Message> {
    if p.kind != kind::SMS_MESSAGES {
        return Vec::new();
    }
    let Some(list) = p.body.get("messages").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .take(500)
        .filter_map(|m| {
            let addresses = m
                .get("addresses")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.get("address").and_then(Value::as_str))
                        .map(|s| clean(s, 64))
                        .filter(|s| !s.is_empty())
                        .take(20)
                        .collect()
                })
                .unwrap_or_default();
            Some(Message {
                thread: int(m, "thread_id")?,
                id: int(m, "_id").unwrap_or(0),
                addresses,
                body: text(m, "body", 5000),
                date: int(m, "date").unwrap_or(0),
                // Android's own numbers: 1 received, 2 sent.
                sent: int(m, "type") == Some(2),
                read: int(m, "read").is_none_or(|r| r != 0),
                attachments: m
                    .get("attachments")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len),
            })
        })
        .collect()
}

/// Ask for the newest message of every conversation.
pub fn ask_conversations() -> Packet {
    Packet::new(kind::SMS_REQUEST_CONVERSATIONS, json!({}))
}

/// Ask for the newest `count` messages of one conversation.
pub fn ask_conversation(thread: i64, count: u32) -> Packet {
    Packet::new(
        kind::SMS_REQUEST_CONVERSATION,
        json!({"threadID": thread, "numberToRequest": count}),
    )
}

/// Send a text message through the phone.
pub fn send_message(addresses: &[String], body: &str) -> Packet {
    let to: Vec<Value> = addresses.iter().map(|a| json!({"address": a})).collect();
    Packet::new(
        kind::SMS_REQUEST,
        json!({"version": 2, "addresses": to, "messageBody": body}),
    )
}

/// Ask which contacts the phone has, and when each last changed.
pub fn ask_contact_times() -> Packet {
    Packet::new(kind::CONTACTS_REQUEST_TIMES, json!({}))
}

/// Ask for these contacts' cards.
pub fn ask_cards(uids: &[String]) -> Packet {
    Packet::new(kind::CONTACTS_REQUEST_CARDS, json!({"uids": uids}))
}

/// The contacts' IDs and change times in a `response_uids_timestamps` packet.
pub fn contact_times(p: &Packet) -> Option<BTreeMap<String, i64>> {
    if p.kind != kind::CONTACTS_TIMES {
        return None;
    }
    let uids = p.body.get("uids")?.as_array()?;
    let b = Value::Object(p.body.clone());
    Some(
        uids.iter()
            .filter_map(Value::as_str)
            .filter(|u| valid_uid(u))
            .take(10_000)
            .map(|u| (u.to_owned(), int(&b, u).unwrap_or(0)))
            .collect(),
    )
}

/// The cards in a `response_vcards` packet, by ID.
pub fn cards(p: &Packet) -> Vec<(String, Person)> {
    if p.kind != kind::CONTACTS_CARDS {
        return Vec::new();
    }
    let Some(uids) = p.body.get("uids").and_then(Value::as_array) else {
        return Vec::new();
    };
    uids.iter()
        .filter_map(Value::as_str)
        .filter(|u| valid_uid(u))
        .filter_map(|u| {
            let card = p.body.get(u)?.as_str()?;
            Some((u.to_owned(), person(card)))
        })
        .collect()
}

fn valid_uid(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 64
        && u.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// A contact: a name and phone numbers, all this device keeps (docs/22).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub numbers: Vec<String>,
    /// When the phone last changed it.
    pub changed: i64,
}

/// Read a vCard's name (`FN`) and phone numbers (`TEL`). Nothing else is kept.
pub fn person(card: &str) -> Person {
    let mut p = Person::default();
    // Lines that start with a space continue the one before.
    let mut lines: Vec<String> = Vec::new();
    for raw in card.lines().take(2000) {
        match (raw.strip_prefix(' '), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(raw.to_owned()),
        }
    }
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let name = key
            .split(';')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let value = value.replace("\\,", ",").replace("\\;", ";");
        if name == "FN" && p.name.is_empty() {
            p.name = clean(&value, 100).replace('\n', " ");
        } else if name == "TEL" && p.numbers.len() < 10 {
            let n = phone_number(value.trim_start_matches("tel:"));
            if !n.is_empty() {
                p.numbers.push(n);
            }
        }
    }
    p
}

/// A phone's contacts, kept in `contacts/<device>.json` under the program's folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    pub people: BTreeMap<String, Person>,
}

fn book_path(dir: &Path, device: &str) -> Option<PathBuf> {
    valid_device_id(device).then(|| dir.join("contacts").join(format!("{device}.json"))) // text-check: not for people (a file name)
}

impl Book {
    pub fn load(dir: &Path, device: &str) -> Book {
        let Some(p) = book_path(dir, device) else {
            return Book::default();
        };
        let Some(v) = std::fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            return Book::default();
        };
        let people = v
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(u, _)| valid_uid(u))
                    .map(|(u, x)| {
                        let numbers = x
                            .get("numbers")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(phone_number)
                                    .collect()
                            })
                            .unwrap_or_default();
                        (
                            u.clone(),
                            Person {
                                name: text(x, "name", 100),
                                numbers,
                                changed: int(x, "changed").unwrap_or(0),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Book { people }
    }

    pub fn save(&self, dir: &Path, device: &str) -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let Some(p) = book_path(dir, device) else {
            return Ok(());
        };
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        }
        let v: serde_json::Map<String, Value> = self
            .people
            .iter()
            .map(|(u, x)| {
                (
                    u.clone(),
                    json!({"name": x.name, "numbers": x.numbers, "changed": x.changed}),
                )
            })
            .collect();
        std::fs::write(&p, Value::Object(v).to_string())?;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))
    }

    /// The name for a number, if a contact has it.
    pub fn name_for(&self, number: &str) -> Option<&str> {
        let key = number_key(number);
        if key.len() < 6 {
            return None;
        }
        self.people
            .values()
            .find(|p| p.numbers.iter().any(|n| number_key(n) == key))
            .map(|p| p.name.as_str())
            .filter(|n| !n.is_empty())
    }

    /// The IDs whose cards are new or changed, given the phone's list; those no longer there
    /// are dropped.
    pub fn changed(&mut self, times: &BTreeMap<String, i64>) -> Vec<String> {
        self.people.retain(|u, _| times.contains_key(u));
        times
            .iter()
            .filter(|(u, t)| self.people.get(*u).is_none_or(|p| p.changed != **t))
            .map(|(u, _)| u.clone())
            .collect()
    }
}

/// Forget a phone's contacts, when it is unpaired.
pub fn forget_book(dir: &Path, device: &str) {
    if let Some(p) = book_path(dir, device) {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(kind: &str, body: Value) -> Packet {
        Packet::new(kind, body)
    }

    #[test]
    fn notices() {
        let n = notice_from(&packet(
            kind::NOTIFICATION,
            json!({"id": "0|com.chat|5", "appName": "Chat", "title": "Noa", "text": "See you\u{7}",
                   "actions": ["Mark read", "", "Mute"], "requestReplyId": "abc"}),
        ))
        .unwrap();
        assert_eq!(n.text, "See you");
        assert_eq!(n.actions, vec!["Mark read", "Mute"]);
        assert_eq!(n.reply.as_deref(), Some("abc"));
        assert!(!n.gone);
        let gone = notice_from(&packet(
            kind::NOTIFICATION,
            json!({"id": "x", "isCancel": true}),
        ))
        .unwrap();
        assert!(gone.gone);
        assert!(notice_from(&packet(kind::NOTIFICATION, json!({"title": "no id"}))).is_none());
    }

    #[test]
    fn calls() {
        let c = call_from(&packet(
            kind::TELEPHONY,
            json!({"event": "ringing", "contactName": "Mom", "phoneNumber": "+972 50-123 4567"}),
        ))
        .unwrap();
        assert_eq!(c.event, CallEvent::Ringing);
        assert_eq!(c.number, "+972 50-123 4567");
        let c = call_from(&packet(
            kind::TELEPHONY,
            json!({"event": "ringing", "isCancel": true}),
        ))
        .unwrap();
        assert_eq!(c.event, CallEvent::Ended);
        assert!(call_from(&packet(kind::TELEPHONY, json!({"event": "sms"}))).is_none());
        assert_eq!(number_key("+972 50-123 4567"), number_key("050 1234567"));
    }

    #[test]
    fn messages() {
        let p = packet(
            kind::SMS_MESSAGES,
            json!({"messages": [
                {"thread_id": 3, "_id": 9, "addresses": [{"address": "+97250"}], "body": "Hi",
                 "date": 1700000000000_i64, "type": 2, "read": 1},
                {"thread_id": "4", "body": "x", "read": 0},
                {"body": "no thread"}
            ]}),
        );
        let m = messages_from(&p);
        assert_eq!(m.len(), 2);
        assert!(m[0].sent && m[0].read);
        assert_eq!(m[1].thread, 4);
        assert!(!m[1].read);
    }

    #[test]
    fn contacts() {
        let card = "BEGIN:VCARD\r\nVERSION:2.1\r\nFN:Dana\r\n  Levi\r\nTEL;CELL:+972 50 123 4567\r\nEMAIL:x@y\r\nEND:VCARD";
        let p = person(card);
        assert_eq!(p.name, "Dana Levi");
        assert_eq!(p.numbers, vec!["+972 50 123 4567"]);
        let mut book = Book::default();
        book.people.insert(
            "1".into(),
            Person {
                changed: 5,
                ..p.clone()
            },
        );
        book.people.insert("2".into(), p);
        let times: BTreeMap<String, i64> = [("1".into(), 5), ("3".into(), 1)].into();
        assert_eq!(book.changed(&times), vec!["3"]);
        assert!(!book.people.contains_key("2"));
        assert_eq!(book.name_for("050-1234567"), Some("Dana Levi"));
        let t = contact_times(&packet(
            kind::CONTACTS_TIMES,
            json!({"uids": ["1", "../x"], "1": 7}),
        ))
        .unwrap();
        assert_eq!(t.len(), 1);
    }
}
