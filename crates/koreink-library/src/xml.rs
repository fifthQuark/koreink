// SPDX-License-Identifier: MIT OR Apache-2.0
//! A small tree of XML elements, built with `quick-xml` under fixed limits, so the feed readers can
//! walk it simply. Feeds come from servers anyone runs: depth, size and the number of elements are
//! bounded, entity declarations are not expanded, and a broken document is an error, never a panic.
//!
//! Copied from `koreink-opds`: the plugin is built on its own and shares no code with the shell.

use quick_xml::NsReader;
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;

/// Deepest nesting accepted.
pub const MAX_DEPTH: usize = 64;
/// Most elements in one document.
pub const MAX_ELEMENTS: usize = 400_000;

/// One element: its namespace, local name, attributes and children.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// Namespace URI, empty when none.
    pub ns: String,
    /// Local name.
    pub name: String,
    /// Attributes as (namespace URI, local name, value).
    pub attrs: Vec<(String, String, String)>,
    /// Children in order.
    pub children: Vec<Node>,
}

/// A child: an element or text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// An element.
    Element(Element),
    /// Text, with references resolved.
    Text(String),
}

/// Why a document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// Not well formed.
    Broken,
    /// Over a limit.
    TooBig,
}

impl Element {
    /// The attribute with this local name and no namespace.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(ns, n, _)| ns.is_empty() && n == name)
            .map(|(_, _, v)| v.as_str())
    }

    /// The attribute with this namespace and local name.
    pub fn attr_ns(&self, ns: &str, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n_ns, n, _)| n_ns == ns && n == name)
            .map(|(_, _, v)| v.as_str())
    }

    /// Child elements.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|c| match c {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    /// Child elements with this namespace and name.
    pub fn all<'a>(&'a self, ns: &'a str, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.elements()
            .filter(move |e| e.ns == ns && e.name == name)
    }

    /// The first child element with this namespace and name.
    pub fn first(&self, ns: &str, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.ns == ns && e.name == name)
    }

    /// All text inside, with runs of white space made one space and the ends trimmed.
    pub fn text(&self) -> String {
        let mut raw = String::new();
        self.collect_text(&mut raw);
        squeeze(&raw)
    }

    fn collect_text(&self, out: &mut String) {
        for c in &self.children {
            match c {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => {
                    // Block elements in XHTML content end a run of words; inline ones do not.
                    let block = !is_inline(&e.name);
                    if block {
                        out.push(' ');
                    }
                    e.collect_text(out);
                    if block {
                        out.push(' ');
                    }
                }
            }
        }
    }
}

/// HTML elements that sit inside a line of text.
pub fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "cite"
            | "code"
            | "em"
            | "i"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "u"
            | "var"
            | "ruby"
            | "rt"
            | "rp"
    )
}

/// Collapse white space.
pub fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Read a whole document. Returns its root element.
pub fn parse(doc: &str) -> Result<Element, XmlError> {
    let mut reader = NsReader::from_str(doc);
    let config = reader.config_mut();
    config.check_end_names = true;
    config.expand_empty_elements = false;
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut count = 0usize;
    loop {
        let (ns, event) = reader.read_resolved_event().map_err(|_| XmlError::Broken)?;
        let ns = match ns {
            ResolveResult::Bound(n) => n.0.to_owned(),
            ResolveResult::Unbound => String::new(),
            ResolveResult::Unknown(_) => return Err(XmlError::Broken),
        };
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if root.is_some() {
                    return Err(XmlError::Broken);
                }
                count += 1;
                if count > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                    return Err(XmlError::TooBig);
                }
                let mut el = Element {
                    ns,
                    name: e.local_name().into_inner().to_owned(),
                    ..Element::default()
                };
                for a in e.attributes() {
                    let a = a.map_err(|_| XmlError::Broken)?;
                    let key = a.key;
                    if key.as_namespace_binding().is_some() {
                        continue;
                    }
                    let (a_ns, local) = reader.resolver().resolve_attribute(key);
                    let a_ns = match a_ns {
                        ResolveResult::Bound(n) => n.0.to_owned(),
                        ResolveResult::Unbound => String::new(),
                        ResolveResult::Unknown(_) => continue,
                    };
                    let value = a
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map(|v| v.into_owned())
                        .unwrap_or_default();
                    el.attrs.push((a_ns, local.into_inner().to_owned(), value));
                }
                if matches!(event, Event::Empty(_)) {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(Node::Element(el)),
                        None => root = Some(el),
                    }
                } else {
                    stack.push(el);
                }
            }
            Event::End(_) => {
                let el = stack.pop().ok_or(XmlError::Broken)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Node::Element(el)),
                    None => root = Some(el),
                }
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    push_text(top, &t.xml10_content());
                }
            }
            Event::CData(t) => {
                if let Some(top) = stack.last_mut() {
                    push_text(top, &t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if let Some(top) = stack.last_mut() {
                    if let Ok(Some(c)) = r.resolve_char_ref() {
                        push_text(top, c.encode_utf8(&mut [0; 4]));
                    } else {
                        let name = r.xml10_content();
                        let s = match name.as_ref() {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "quot" => "\"",
                            "apos" => "'",
                            // Common HTML names, which some servers leave in XML.
                            "nbsp" => "\u{a0}",
                            // Unknown names are dropped; declarations are never expanded.
                            _ => "",
                        };
                        push_text(top, s);
                    }
                }
            }
            Event::Eof => break,
            Event::DocType(_) | Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
        }
    }
    if !stack.is_empty() {
        return Err(XmlError::Broken);
    }
    root.ok_or(XmlError::Broken)
}

fn push_text(el: &mut Element, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(Node::Text(t)) = el.children.last_mut() {
        t.push_str(s);
    } else {
        el.children.push(Node::Text(s.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_with_namespaces_and_references() {
        let doc = r#"<?xml version="1.0"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/terms/">
  <title>Fish &amp; chips &#x263A;&nbsp;</title>
  <dc:language>en</dc:language>
  <link rel="next" href="/p2?a=1&amp;b=2"/>
  <content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><p>One</p><p>Two</p></div></content>
</feed>"#;
        let root = parse(doc).unwrap_or_default();
        let atom = "http://www.w3.org/2005/Atom";
        assert_eq!(root.name, "feed");
        assert_eq!(
            root.first(atom, "title").map(Element::text).as_deref(),
            Some("Fish & chips ☺")
        );
        assert_eq!(
            root.first("http://purl.org/dc/terms/", "language")
                .map(Element::text)
                .as_deref(),
            Some("en")
        );
        assert_eq!(
            root.first(atom, "link").and_then(|l| l.attr("href")),
            Some("/p2?a=1&b=2")
        );
        assert_eq!(
            root.first(atom, "content").map(Element::text).as_deref(),
            Some("One Two")
        );
    }

    #[test]
    fn broken_documents() {
        for doc in [
            "",
            "<a>",
            "<a></b>",
            "<a/><b/>",
            "<x:a/>",
            "not xml",
            "<a><b></a></b>",
        ] {
            assert!(parse(doc).is_err(), "{doc:?}");
        }
    }

    #[test]
    fn limits() {
        let deep = "<a>".repeat(MAX_DEPTH + 1) + &"</a>".repeat(MAX_DEPTH + 1);
        assert_eq!(parse(&deep), Err(XmlError::TooBig));
        let wide = format!("<a>{}</a>", "<b/>".repeat(MAX_ELEMENTS + 1));
        assert_eq!(parse(&wide), Err(XmlError::TooBig));
    }

    #[test]
    fn entity_declarations_are_not_expanded() {
        let doc = r#"<!DOCTYPE a [<!ENTITY x "lol"><!ENTITY y "&x;&x;&x;">]><a>&y;</a>"#;
        assert_eq!(parse(doc).map(|e| e.text()), Ok(String::new()));
    }
}
