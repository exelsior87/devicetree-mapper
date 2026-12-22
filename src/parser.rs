use std::collections::{HashMap, hash_map::Entry};

use crate::{Devicetree, Node, NodeId, ParseError, Property};

pub(super) fn parse(source: &str) -> Result<Devicetree, ParseError> {
    let mut cursor = Cursor { source, offset: 0 };
    cursor.skip_trivia()?;
    if cursor.consume("/dts-v1/") {
        cursor.expect(";")?;
    }
    cursor.expect("/")?;
    cursor.expect("{")?;

    let mut tree = Devicetree {
        nodes: Vec::new(),
        labels: HashMap::new(),
        aliases: HashMap::new(),
    };
    let mut current = add_node(&mut tree, "/", Vec::new(), None);
    loop {
        cursor.skip_trivia()?;
        if cursor.consume("}") {
            cursor.expect(";")?;
            match tree.nodes[current.0].parent {
                Some(parent) => current = parent,
                None => break,
            }
            continue;
        }

        let mut labels = Vec::new();
        let name = loop {
            let name = cursor.name()?;
            cursor.skip_trivia()?;
            if !cursor.consume(":") {
                break name;
            }
            labels.push(name.to_owned());
        };

        if cursor.consume("{") {
            let child = add_node(&mut tree, name, labels, Some(current));
            tree.nodes[current.0].children.push(child);
            for label in &tree.nodes[child.0].labels {
                match tree.labels.entry(label.clone()) {
                    Entry::Vacant(entry) => {
                        entry.insert(child);
                    }
                    Entry::Occupied(_) => {
                        return Err(cursor.error(format!("duplicate node label '{label}'")));
                    }
                }
            }
            current = child;
        } else {
            let value = if cursor.consume("=") {
                Some(cursor.property_value()?.to_owned())
            } else {
                None
            };
            cursor.expect(";")?;
            tree.nodes[current.0].properties.push(Property {
                name: name.to_owned(),
                labels,
                value,
            });
        }
    }

    cursor.skip_trivia()?;
    if !cursor.rest().is_empty() {
        return Err(cursor.error("expected end of input after root node"));
    }

    if let Some(aliases) = tree.node_by_path("/aliases") {
        for property in &tree.nodes[aliases.0].properties {
            if let Some(target) = property
                .value
                .as_deref()
                .and_then(|value| node_reference(&tree, value))
            {
                tree.aliases.insert(property.name.clone(), target);
            }
        }
    }
    Ok(tree)
}

fn add_node(
    tree: &mut Devicetree,
    name: &str,
    labels: Vec<String>,
    parent: Option<NodeId>,
) -> NodeId {
    let id = NodeId(tree.nodes.len());
    tree.nodes.push(Node {
        name: name.to_owned(),
        labels,
        parent,
        children: Vec::new(),
        properties: Vec::new(),
    });
    id
}

pub(super) fn node_reference(tree: &Devicetree, source: &str) -> Option<NodeId> {
    let mut cursor = Cursor { source, offset: 0 };
    let target = if cursor.rest().starts_with("&{") {
        tree.node_by_path(cursor.path_reference().ok()?)
    } else if cursor.consume("&") {
        tree.node_by_label(cursor.name().ok()?)
    } else {
        let path = cursor.quoted_string().ok()?;
        tree.node_by_path(path)
    };
    cursor.skip_trivia().ok()?;
    target.filter(|_| cursor.rest().is_empty())
}

struct Cursor<'a> {
    source: &'a str,
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.offset..]
    }

    fn consume(&mut self, literal: &str) -> bool {
        if self.rest().starts_with(literal) {
            self.offset += literal.len();
            return true;
        }
        false
    }

    fn expect(&mut self, literal: &str) -> Result<(), ParseError> {
        self.skip_trivia()?;
        if self.consume(literal) {
            return Ok(());
        }
        Err(self.error(format!("expected '{literal}'")))
    }

    fn skip_trivia(&mut self) -> Result<(), ParseError> {
        loop {
            self.offset += self
                .rest()
                .bytes()
                .take_while(u8::is_ascii_whitespace)
                .count();
            if self.consume("//") {
                self.offset += self.rest().find('\n').unwrap_or(self.rest().len());
            } else if self.rest().starts_with("/*") {
                let end = self.rest()[2..]
                    .find("*/")
                    .ok_or_else(|| self.error("unterminated block comment"))?;
                self.offset += end + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn name(&mut self) -> Result<&'a str, ParseError> {
        self.skip_trivia()?;
        let start = self.offset;
        self.offset += self
            .rest()
            .bytes()
            .take_while(|&byte| is_name_byte(byte))
            .count();
        if self.offset == start {
            return Err(self.error("expected a node or property name"));
        }
        Ok(&self.source[start..self.offset])
    }

    fn property_value(&mut self) -> Result<&'a str, ParseError> {
        self.skip_trivia()?;
        let start = self.offset;
        let mut end = start;
        loop {
            self.skip_trivia()?;
            match self.rest().chars().next() {
                Some(';') if end != start => return Ok(&self.source[start..end]),
                Some(';') => return Err(self.error("expected a property value")),
                Some('"' | '\'') => {
                    self.quoted_string()?;
                }
                Some('&') if self.rest().starts_with("&{") => {
                    self.path_reference()?;
                }
                Some('{' | '}') | None => {
                    return Err(self.error("expected ';' after property value"));
                }
                Some(character) => self.offset += character.len_utf8(),
            }
            end = self.offset;
        }
    }

    fn quoted_string(&mut self) -> Result<&'a str, ParseError> {
        let Some(quote @ ('"' | '\'')) = self.rest().chars().next() else {
            return Err(self.error("expected a quoted string"));
        };
        let start = self.offset;
        let mut escaped = false;
        for (index, character) in self.rest()[1..].char_indices() {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == quote {
                self.offset += index + 2;
                return Ok(&self.source[start + 1..self.offset - 1]);
            }
        }
        Err(self.error("unterminated quoted string"))
    }

    fn path_reference(&mut self) -> Result<&'a str, ParseError> {
        let start = self.offset + 2;
        self.offset = start;
        if !self.rest().starts_with('/') {
            return Err(self.error("expected an absolute node path"));
        }
        self.offset += self
            .rest()
            .bytes()
            .take_while(|&byte| byte == b'/' || is_name_byte(byte))
            .count();
        let end = self.offset;
        if !self.consume("}") {
            return Err(self.error("expected '}' after node path"));
        }
        Ok(&self.source[start..end])
    }

    fn error(&self, message: impl Into<String>) -> ParseError {
        let prefix = &self.source[..self.offset];
        let line = prefix.bytes().filter(|&byte| byte == b'\n').count() + 1;
        let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        ParseError {
            line,
            column,
            message: message.into(),
        }
    }
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(byte, b',' | b'.' | b'_' | b'+' | b'-' | b'#' | b'?' | b'@')
}
