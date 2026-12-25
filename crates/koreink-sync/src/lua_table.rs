// SPDX-License-Identifier: MIT OR Apache-2.0
//! Safe, data-only reader and writer for KOReader's `metadata.<ext>.lua` files.
//!
//! KOReader evaluates sidecar files as Lua code. This module never runs Lua: it accepts only
//! optional `--` comments followed by `return <value>` containing `nil`, `true`, `false`, finite
//! numbers, quoted or long-bracket strings, and tables, under strict size and nesting limits.
//! Unknown keys and values are preserved verbatim on round-trip.

use std::fmt;

/// Maximum sidecar file size read (32 MiB).
pub const MAX_FILE: usize = 32 * 1024 * 1024;
/// Maximum table nesting depth.
pub const MAX_DEPTH: usize = 32;

/// A Lua data value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `nil`.
    Nil,
    /// `true` or `false`.
    Bool(bool),
    /// A finite IEEE-754 double.
    Number(f64),
    /// Raw byte string (normally UTF-8).
    Str(Vec<u8>),
    /// Ordered key-value table.
    Table(Table),
}

impl Value {
    /// Create a UTF-8 string value.
    pub fn text(s: &str) -> Value {
        Value::Str(s.as_bytes().to_vec())
    }
}

/// A table key.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    /// Numeric key (e.g. 1-based array index).
    Number(f64),
    /// Byte string key.
    Str(Vec<u8>),
    /// Boolean key.
    Bool(bool),
}

/// An ordered Lua table. Duplicate keys keep the later value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    entries: Vec<(Key, Value)>,
}

impl Table {
    /// Create an empty table.
    pub fn new() -> Table {
        Table::default()
    }

    /// All entries in stored order.
    pub fn entries(&self) -> &[(Key, Value)] {
        &self.entries
    }

    /// Lookup by key.
    pub fn get(&self, key: &Key) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Lookup by string field name.
    pub fn field(&self, name: &str) -> Option<&Value> {
        self.get(&Key::Str(name.as_bytes().to_vec()))
    }

    /// Lookup a UTF-8 string field.
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.field(name)? {
            Value::Str(b) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }

    /// Lookup a numeric field.
    pub fn number(&self, name: &str) -> Option<f64> {
        match self.field(name)? {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Lookup a boolean field.
    pub fn bool_val(&self, name: &str) -> Option<bool> {
        match self.field(name)? {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Lookup a nested table field.
    pub fn table(&self, name: &str) -> Option<&Table> {
        match self.field(name)? {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }

    /// Set a key; `Value::Nil` deletes it (matching Lua semantics).
    pub fn set(&mut self, key: Key, value: Value) {
        if matches!(value, Value::Nil) {
            self.entries.retain(|(k, _)| *k != key);
            return;
        }
        if let Some(slot) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            self.entries.push((key, value));
        }
    }

    /// Set a string field.
    pub fn set_field(&mut self, name: &str, value: Value) {
        self.set(Key::Str(name.as_bytes().to_vec()), value);
    }

    /// Remove a string field.
    pub fn remove_field(&mut self, name: &str) {
        self.set_field(name, Value::Nil);
    }

    /// Contiguous 1-based array values until the first gap.
    pub fn array(&self) -> Vec<&Value> {
        let mut out = Vec::new();
        let mut i = 1.0_f64;
        while let Some(v) = self.get(&Key::Number(i)) {
            out.push(v);
            i += 1.0;
        }
        out
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Error returned when a file is not safe, well-formed Lua table data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// File exceeds [`MAX_FILE`].
    TooLarge,
    /// Table nesting exceeds [`MAX_DEPTH`].
    TooDeep,
    /// Syntax error or disallowed construct (such as function calls).
    Syntax(usize),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::TooLarge => f.write_str("file too large"), // text-check: not for people
            ParseError::TooDeep => f.write_str("table nesting too deep"), // text-check: not for people
            ParseError::Syntax(pos) => write!(f, "invalid Lua data at byte {pos}"), // text-check: not for people
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse a `metadata.<ext>.lua` payload strictly as data.
pub fn parse(input: &[u8]) -> Result<Value, ParseError> {
    if input.len() > MAX_FILE {
        return Err(ParseError::TooLarge);
    }
    let mut p = Parser { src: input, pos: 0 };
    p.skip_ws_and_comments()?;
    if p.starts_with(b"return") && !p.byte_at(6).is_some_and(is_ident_char) {
        p.pos += 6;
    } else {
        return Err(ParseError::Syntax(p.pos));
    }
    let val = p.parse_value(0)?;
    p.skip_ws_and_comments()?;
    if p.peek() == Some(b';') {
        p.pos += 1;
        p.skip_ws_and_comments()?;
    }
    if p.pos != p.src.len() {
        return Err(ParseError::Syntax(p.pos));
    }
    Ok(val)
}

/// Serialize a [`Value`] back into KOReader-style `metadata.<ext>.lua` bytes.
pub fn write(path_comment: &str, value: &Value) -> Vec<u8> {
    let mut out = String::new();
    // text-check: not for people (file header comment)
    let clean = path_comment.replace(['\r', '\n'], " ");
    // text-check: not for people (file header comment)
    out.push_str(&format!("-- {clean}\nreturn "));
    write_value(&mut out, value, 0);
    out.push('\n');
    out.into_bytes()
}

fn write_value(out: &mut String, value: &Value, depth: usize) {
    match value {
        Value::Nil => out.push_str("nil"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => write_number(out, *n),
        Value::Str(bytes) => write_string(out, bytes),
        Value::Table(t) => write_table(out, t, depth),
    }
}

fn write_number(out: &mut String, n: f64) {
    if !n.is_finite() || n == 0.0 {
        out.push('0');
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "checked finite integer < 1e15"
        )]
        let i = n as i64;
        // text-check: not for people (number format)
        out.push_str(&format!("{i}"));
    } else {
        // text-check: not for people (number format)
        out.push_str(&format!("{n}"));
    }
}

fn write_string(out: &mut String, bytes: &[u8]) {
    out.push('"');
    for &b in bytes {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'"' => out.push_str("\\\""),
            b'\n' => out.push_str("\\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(b as char),
            _ if b >= 0x80 => {
                // Keep valid UTF-8 sequences readable; escape raw bytes below.
                // Handled by iterating utf8 chunks below when valid.
                // text-check: not for people (Lua decimal escape)
                out.push_str(&format!("\\{b}"));
            }
            _ => {
                // text-check: not for people (Lua decimal escape)
                out.push_str(&format!("\\{b}"));
            }
        }
    }
    out.push('"');
}

fn write_string_utf8(out: &mut String, bytes: &[u8]) {
    if let Ok(s) = std::str::from_utf8(bytes) {
        out.push('"');
        for ch in s.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 || c == '\u{7f}' => {
                    // text-check: not for people (Lua decimal escape)
                    out.push_str(&format!("\\{}", c as u32));
                }
                c => out.push(c),
            }
        }
        out.push('"');
    } else {
        write_string(out, bytes);
    }
}

fn write_table(out: &mut String, table: &Table, depth: usize) {
    if table.is_empty() {
        out.push_str("{}");
        return;
    }
    let indent = "    ".repeat(depth + 1);
    let close_indent = "    ".repeat(depth);
    out.push_str("{\n");
    let mut entries: Vec<&(Key, Value)> = table.entries().iter().collect();
    entries.sort_by(|(a, _), (b, _)| cmp_key(a, b));
    for (k, v) in entries {
        out.push_str(&indent);
        out.push('[');
        match k {
            Key::Str(s) => write_string_utf8(out, s),
            Key::Number(n) => write_number(out, *n),
            Key::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        }
        out.push_str("] = ");
        match v {
            Value::Str(s) => write_string_utf8(out, s),
            other => write_value(out, other, depth + 1),
        }
        out.push_str(",\n");
    }
    out.push_str(&close_indent);
    out.push('}');
}

fn cmp_key(a: &Key, b: &Key) -> std::cmp::Ordering {
    match (a, b) {
        (Key::Number(x), Key::Number(y)) => x.total_cmp(y),
        (Key::Number(_), _) => std::cmp::Ordering::Less,
        (_, Key::Number(_)) => std::cmp::Ordering::Greater,
        (Key::Str(x), Key::Str(y)) => x.cmp(y),
        (Key::Str(_), Key::Bool(_)) => std::cmp::Ordering::Less,
        (Key::Bool(_), Key::Str(_)) => std::cmp::Ordering::Greater,
        (Key::Bool(x), Key::Bool(y)) => x.cmp(y),
    }
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn byte_at(&self, offset: usize) -> Option<u8> {
        self.src.get(self.pos + offset).copied()
    }

    fn starts_with(&self, pat: &[u8]) -> bool {
        self.src
            .get(self.pos..self.pos + pat.len())
            .is_some_and(|s| s == pat)
    }

    fn skip_ws_and_comments(&mut self) -> Result<(), ParseError> {
        loop {
            while let Some(b) = self.peek() {
                if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.starts_with(b"--") {
                self.pos += 2;
                if self.peek() == Some(b'[')
                    && let Some(level) = self.long_bracket_open()
                {
                    self.read_long_bracket(level)?;
                    continue;
                }
                while let Some(b) = self.peek() {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
                continue;
            }
            break;
        }
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<Value, ParseError> {
        self.skip_ws_and_comments()?;
        let Some(b) = self.peek() else {
            return Err(ParseError::Syntax(self.pos));
        };
        match b {
            b'{' => self.parse_table(depth + 1),
            b'"' | b'\'' => self.parse_quoted_string().map(Value::Str),
            b'[' => {
                let Some(level) = self.long_bracket_open() else {
                    return Err(ParseError::Syntax(self.pos));
                };
                self.read_long_bracket(level).map(Value::Str)
            }
            b'-' | b'+' | b'.' | b'0'..=b'9' => self.parse_number().map(Value::Number),
            _ => {
                let ident = self.parse_ident()?;
                match ident {
                    b"nil" => Ok(Value::Nil),
                    b"true" => Ok(Value::Bool(true)),
                    b"false" => Ok(Value::Bool(false)),
                    _ => Err(ParseError::Syntax(self.pos)),
                }
            }
        }
    }

    fn parse_table(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth > MAX_DEPTH {
            return Err(ParseError::TooDeep);
        }
        self.pos += 1; // skip '{'
        let mut table = Table::new();
        let mut next_index = 1.0_f64;
        loop {
            self.skip_ws_and_comments()?;
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            let (key, val) = if self.peek() == Some(b'[') && self.long_bracket_open().is_none() {
                self.pos += 1;
                let k_val = self.parse_value(depth)?;
                self.skip_ws_and_comments()?;
                if self.peek() != Some(b']') {
                    return Err(ParseError::Syntax(self.pos));
                }
                self.pos += 1;
                self.skip_ws_and_comments()?;
                if self.peek() != Some(b'=') {
                    return Err(ParseError::Syntax(self.pos));
                }
                self.pos += 1;
                let key = match k_val {
                    Value::Str(s) => Key::Str(s),
                    Value::Number(n) => Key::Number(n),
                    Value::Bool(b) => Key::Bool(b),
                    _ => return Err(ParseError::Syntax(self.pos)),
                };
                let val = self.parse_value(depth)?;
                (key, val)
            } else if self.peek().is_some_and(is_ident_start) && self.is_named_field() {
                let name = self.parse_ident()?.to_vec();
                self.skip_ws_and_comments()?;
                if self.peek() != Some(b'=') {
                    return Err(ParseError::Syntax(self.pos));
                }
                self.pos += 1;
                let val = self.parse_value(depth)?;
                (Key::Str(name), val)
            } else {
                let val = self.parse_value(depth)?;
                let key = Key::Number(next_index);
                next_index += 1.0;
                (key, val)
            };
            table.set(key, val);
            self.skip_ws_and_comments()?;
            match self.peek() {
                Some(b',' | b';') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(ParseError::Syntax(self.pos)),
            }
        }
        Ok(Value::Table(table))
    }

    fn is_named_field(&self) -> bool {
        let mut i = self.pos;
        while self.src.get(i).is_some_and(|b| is_ident_char(*b)) {
            i += 1;
        }
        while self
            .src
            .get(i)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        {
            i += 1;
        }
        self.src.get(i) == Some(&b'=') && self.src.get(i + 1) != Some(&b'=')
    }

    fn parse_ident(&mut self) -> Result<&[u8], ParseError> {
        let start = self.pos;
        if !self.peek().is_some_and(is_ident_start) {
            return Err(ParseError::Syntax(self.pos));
        }
        while self.peek().is_some_and(is_ident_char) {
            self.pos += 1;
        }
        Ok(&self.src[start..self.pos])
    }

    fn parse_number(&mut self) -> Result<f64, ParseError> {
        let start = self.pos;
        if matches!(self.peek(), Some(b'-' | b'+')) {
            self.pos += 1;
        }
        // Hex number (e.g. 0x10).
        if self.starts_with(b"0x") || self.starts_with(b"0X") {
            let neg = self.src.get(start) == Some(&b'-');
            self.pos += 2;
            let hex_start = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_hexdigit()) {
                self.pos += 1;
            }
            let s = std::str::from_utf8(&self.src[hex_start..self.pos])
                .map_err(|_| ParseError::Syntax(start))?;
            let n = u64::from_str_radix(s, 16).map_err(|_| ParseError::Syntax(start))? as f64;
            return Ok(if neg { -n } else { n });
        }
        let mut digits = false;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            digits = true;
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                digits = true;
                self.pos += 1;
            }
        }
        if !digits {
            return Err(ParseError::Syntax(start));
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'-' | b'+')) {
                self.pos += 1;
            }
            let mut exp_digits = false;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                exp_digits = true;
                self.pos += 1;
            }
            if !exp_digits {
                return Err(ParseError::Syntax(start));
            }
        }
        let s = std::str::from_utf8(&self.src[start..self.pos])
            .map_err(|_| ParseError::Syntax(start))?;
        let n = s.parse::<f64>().map_err(|_| ParseError::Syntax(start))?;
        if !n.is_finite() {
            return Err(ParseError::Syntax(start));
        }
        Ok(n)
    }

    fn parse_quoted_string(&mut self) -> Result<Vec<u8>, ParseError> {
        let quote = self.peek().ok_or(ParseError::Syntax(self.pos))?;
        self.pos += 1;
        let mut out = Vec::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(ParseError::Syntax(self.pos));
            };
            self.pos += 1;
            if b == quote {
                return Ok(out);
            }
            if b == b'\\' {
                let Some(e) = self.peek() else {
                    return Err(ParseError::Syntax(self.pos));
                };
                self.pos += 1;
                match e {
                    b'a' => out.push(0x07),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0c),
                    b'n' | b'\n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'v' => out.push(0x0b),
                    b'\\' => out.push(b'\\'),
                    b'"' => out.push(b'"'),
                    b'\'' => out.push(b'\''),
                    b'x' => {
                        let h1 = self.peek().ok_or(ParseError::Syntax(self.pos))?;
                        let h2 = self.byte_at(1).ok_or(ParseError::Syntax(self.pos))?;
                        self.pos += 2;
                        let s = [h1, h2];
                        let txt =
                            std::str::from_utf8(&s).map_err(|_| ParseError::Syntax(self.pos))?;
                        let v = u8::from_str_radix(txt, 16)
                            .map_err(|_| ParseError::Syntax(self.pos))?;
                        out.push(v);
                    }
                    b'0'..=b'9' => {
                        let mut val = u32::from(e - b'0');
                        for _ in 0..2 {
                            if let Some(d) = self.peek().filter(u8::is_ascii_digit) {
                                val = val * 10 + u32::from(d - b'0');
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                        if val > 255 {
                            return Err(ParseError::Syntax(self.pos));
                        }
                        #[expect(clippy::cast_possible_truncation, reason = "checked <= 255")]
                        out.push(val as u8);
                    }
                    _ => return Err(ParseError::Syntax(self.pos)),
                }
            } else {
                out.push(b);
            }
        }
    }

    fn long_bracket_open(&self) -> Option<usize> {
        if self.peek() != Some(b'[') {
            return None;
        }
        let mut i = self.pos + 1;
        while self.src.get(i) == Some(&b'=') {
            i += 1;
        }
        if self.src.get(i) == Some(&b'[') {
            Some(i - (self.pos + 1))
        } else {
            None
        }
    }

    fn read_long_bracket(&mut self, level: usize) -> Result<Vec<u8>, ParseError> {
        self.pos += level + 2; // skip '[=*['
        if self.peek() == Some(b'\n') {
            self.pos += 1;
        } else if self.starts_with(b"\r\n") {
            self.pos += 2;
        }
        let start = self.pos;
        let mut closer = Vec::with_capacity(level + 2);
        closer.push(b']');
        closer.resize(level + 1, b'=');
        closer.push(b']');
        while self.pos + closer.len() <= self.src.len() {
            if self.starts_with(&closer) {
                let data = self.src[start..self.pos].to_vec();
                self.pos += closer.len();
                return Ok(data);
            }
            self.pos += 1;
        }
        Err(ParseError::Syntax(self.pos))
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn parses_and_writes_koreader_metadata() {
        let src = br#"-- we can read Lua syntax here!
return {
    ["annotations"] = {
        [1] = {
            ["chapter"] = "Chapter 1",
            ["color"] = "yellow",
            ["datetime"] = "2026-12-24 10:00:00",
            ["drawer"] = "lighten",
            ["page"] = "/body/DocFragment[1]/body/p[1]/text().0",
            ["text"] = "line one\
line two \"quoted\"",
        },
    },
    ["koreader_custom"] = true,
    ["last_xpointer"] = "/body/DocFragment[2]/body/p[3]/text().5",
    ["percent_finished"] = 0.25,
    ["summary"] = {
        ["status"] = "reading",
    },
}
"#;
        let val = parse(src).unwrap();
        let written = write("/books/Test.sdr/metadata.epub.lua", &val);
        let reparsed = parse(&written).unwrap();
        assert_eq!(val, reparsed);
        let Value::Table(t) = reparsed else {
            panic!("expected table");
        };
        assert_eq!(t.bool_val("koreader_custom"), Some(true));
        assert_eq!(t.number("percent_finished"), Some(0.25));
    }

    #[test]
    fn refuses_executable_and_deep_lua() {
        assert!(parse(b"return os.execute('id')").is_err());
        assert!(parse(b"local x = 1; return {}").is_err());
        assert!(parse(b"return (function() return {} end)()").is_err());
        let deep = format!("return {}{}", "{".repeat(40), "}".repeat(40));
        assert!(matches!(parse(deep.as_bytes()), Err(ParseError::TooDeep)));
    }
}
