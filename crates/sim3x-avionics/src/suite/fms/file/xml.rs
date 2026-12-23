//! As much of XML as flight plan and waypoint files are written in.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use super::FileFault;

/// Elements a file may have: what a card holds is not to be trusted with the memory.
const MOST_NODES: usize = 60_000;
/// Elements within one another.
const DEEPEST: usize = 16;

/// An element. Prefixes of names are left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Node {
    pub(super) name: String,
    attributes: Vec<(String, String)>,
    pub(super) children: Vec<Node>,
    text: String,
}

impl Node {
    /// The first child of a name.
    pub(super) fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|node| node.name == name)
    }

    /// The children of a name.
    pub(super) fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |node| node.name == name)
    }

    /// The text of the first child of a name, without the space about it; nothing when it is
    /// missing or empty.
    pub(super) fn value(&self, name: &str) -> Option<&str> {
        let text = self.child(name)?.text.trim();
        (!text.is_empty()).then_some(text)
    }

    pub(super) fn attribute(&self, name: &str) -> Option<&str> {
        let mut found = self.attributes.iter().filter(|(known, _)| known == name);
        found.next().map(|(_, value)| value.trim())
    }
}

/// The name without the prefix that tells its schema.
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_owned()
}

/// `text` with its references to characters put in.
fn plain(text: &str) -> Result<String, FileFault> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let (reference, after) = after.split_once(';').ok_or(FileFault::Unreadable)?;
        let letter = match reference {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => numbered(reference).ok_or(FileFault::Unreadable)?,
        };
        out.push(letter);
        rest = after;
    }
    out.push_str(rest);
    Ok(out)
}

/// The character `#65` or `#x41` stands for.
fn numbered(reference: &str) -> Option<char> {
    let number = reference.strip_prefix('#')?;
    let code = match number.strip_prefix('x') {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => number.parse().ok()?,
    };
    char::from_u32(code)
}

/// Reads one element's tag from after its `<`: the element, whether it is already closed,
/// and what follows it.
fn opened(tag: &str) -> Result<(Node, bool, &str), FileFault> {
    let ends = |letter: char| letter.is_whitespace() || matches!(letter, '/' | '>');
    let length = tag.find(ends).ok_or(FileFault::Unreadable)?;
    let (name, mut rest) = tag.split_at_checked(length).ok_or(FileFault::Unreadable)?;
    if name.is_empty() {
        return Err(FileFault::Unreadable);
    }
    let mut node = Node {
        name: local(name),
        ..Node::default()
    };
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("/>") {
            return Ok((node, true, after));
        }
        if let Some(after) = rest.strip_prefix('>') {
            return Ok((node, false, after));
        }
        let (name, after) = rest.split_once('=').ok_or(FileFault::Unreadable)?;
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
        let quote = quote.ok_or(FileFault::Unreadable)?;
        let quoted = after.strip_prefix(quote).unwrap_or(after);
        let (value, after) = quoted.split_once(quote).ok_or(FileFault::Unreadable)?;
        node.attributes.push((local(name.trim()), plain(value)?));
        rest = after;
    }
}

/// Reads a file's one outermost element.
pub(super) fn parse(text: &str) -> Result<Node, FileFault> {
    let mut rest = text.trim_start_matches('\u{feff}');
    // The outermost element goes into a holder of no name.
    let mut open = alloc::vec![Node::default()];
    let mut count = 0_usize;
    while let Some((before, tag)) = rest.split_once('<') {
        let inner = open.last_mut().ok_or(FileFault::Unreadable)?;
        inner.text.push_str(&plain(before)?);
        let skipped = |tag: &str, end: &str| {
            let found = tag.split_once(end).map(|(_, after)| after.len());
            found.ok_or(FileFault::Unreadable)
        };
        let left = if let Some(comment) = tag.strip_prefix("!--") {
            skipped(comment, "-->")?
        } else if let Some(told) = tag.strip_prefix('?') {
            skipped(told, "?>")?
        } else if let Some(data) = tag.strip_prefix("![CDATA[") {
            let (data, after) = data.split_once("]]>").ok_or(FileFault::Unreadable)?;
            inner.text.push_str(data);
            after.len()
        } else if let Some(closing) = tag.strip_prefix('/') {
            let (name, after) = closing.split_once('>').ok_or(FileFault::Unreadable)?;
            close(&mut open, &local(name.trim()))?;
            after.len()
        } else {
            // A declaration of the document's own entities is refused with the rest that is
            // no element: they can stand for any amount of text.
            let (node, closed, after) = opened(tag)?;
            count = count.wrapping_add(1);
            if node.name.starts_with('!') || count > MOST_NODES || open.len() > DEEPEST {
                return Err(FileFault::Unreadable);
            }
            let name = node.name.clone();
            open.push(node);
            if closed {
                close(&mut open, &name)?;
            }
            after.len()
        };
        let read = rest.len().saturating_sub(left);
        rest = rest.get(read..).ok_or(FileFault::Unreadable)?;
    }
    match (open.pop(), open.is_empty()) {
        (Some(mut holder), true) if holder.children.len() == 1 => {
            holder.children.pop().ok_or(FileFault::Unreadable)
        }
        _ => Err(FileFault::Unreadable),
    }
}

/// Ends the innermost element, which must be called `name`.
fn close(open: &mut Vec<Node>, name: &str) -> Result<(), FileFault> {
    let node = open.pop().filter(|node| node.name == name);
    let outer = open.last_mut().ok_or(FileFault::Unreadable)?;
    outer.children.push(node.ok_or(FileFault::Unreadable)?);
    Ok(())
}

/// `text` as it is written between tags or in quotes.
pub(super) fn written(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            letter if letter.is_control() => {}
            letter => out.push(letter),
        }
    }
    out
}
