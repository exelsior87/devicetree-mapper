#![doc = include_str!("../README.md")]

mod parser;

use std::collections::HashMap;
use std::fmt;

/// Identifies a node within the tree that returned it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NodeId(usize);

#[derive(Debug)]
pub struct Property {
    pub name: String,
    pub labels: Vec<String>,
    /// The source text of an assignment. A flag property has no value.
    pub value: Option<String>,
}

#[derive(Debug)]
pub struct Node {
    /// The node name including its unit address, such as `gpio@48000000`.
    pub name: String,
    pub labels: Vec<String>,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub properties: Vec<Property>,
}

impl Node {
    pub fn property(&self, name: &str) -> Option<&Property> {
        self.properties
            .iter()
            .find(|property| property.name == name)
    }
}

#[derive(Debug)]
pub struct Devicetree {
    nodes: Vec<Node>,
    labels: HashMap<String, NodeId>,
    aliases: HashMap<String, NodeId>,
}

impl Devicetree {
    /// Parses a single merged root. Property values are retained as source text.
    pub fn parse(source: &str) -> Result<Self, ParseError> {
        parser::parse(source)
    }

    pub fn root(&self) -> NodeId {
        NodeId(0)
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.0)
    }

    pub fn node_by_label(&self, label: &str) -> Option<NodeId> {
        self.labels.get(label).copied()
    }

    /// Looks up a property name in `/aliases`.
    pub fn node_by_alias(&self, alias: &str) -> Option<NodeId> {
        self.aliases.get(alias).copied()
    }

    /// Looks up a Zephyr `DT_ALIAS()` argument.
    pub fn node_by_zephyr_alias(&self, alias: &str) -> Option<NodeId> {
        self.aliases
            .iter()
            .find_map(|(name, &id)| zephyr_name_matches(name, alias).then_some(id))
    }

    /// Looks up a Zephyr `DT_NODELABEL()` argument.
    pub fn node_by_zephyr_label(&self, label: &str) -> Option<NodeId> {
        self.labels
            .iter()
            .find_map(|(name, &id)| zephyr_name_matches(name, label).then_some(id))
    }

    /// Resolves the target of a Zephyr `DT_CHOSEN()` argument.
    pub fn node_by_zephyr_chosen(&self, name: &str) -> Option<NodeId> {
        let chosen = self.node(self.node_by_path("/chosen")?)?;
        let property = chosen
            .properties
            .iter()
            .find(|property| zephyr_name_matches(&property.name, name))?;
        parser::node_reference(self, property.value.as_deref()?)
    }

    /// Looks up the components of a Zephyr `DT_PATH()` argument list.
    pub fn node_by_zephyr_path(&self, components: &[impl AsRef<str>]) -> Option<NodeId> {
        let mut id = self.root();
        for component in components {
            let mut matching_children =
                self.nodes[id.0].children.iter().copied().filter(|child| {
                    zephyr_name_matches(&self.nodes[child.0].name, component.as_ref())
                });
            id = matching_children.next()?;
            if matching_children.next().is_some() {
                return None;
            }
        }
        Some(id)
    }

    pub fn node_by_path(&self, path: &str) -> Option<NodeId> {
        let mut id = self.root();
        if path == "/" {
            return Some(id);
        }

        for name in path.strip_prefix('/')?.split('/') {
            id = self.nodes[id.0]
                .children
                .iter()
                .copied()
                .find(|child| self.nodes[child.0].name == name)?;
        }
        Some(id)
    }

    pub fn path(&self, id: NodeId) -> Option<String> {
        let mut node = self.node(id)?;
        let mut names = Vec::new();
        while let Some(parent) = node.parent {
            names.push(node.name.as_str());
            node = &self.nodes[parent.0];
        }
        names.reverse();
        Some(format!("/{}", names.join("/")))
    }
}

// Use the same punctuation mapping as Zephyr's gen_defines.py.
fn zephyr_name_matches(name: &str, argument: &str) -> bool {
    name.len() == argument.len()
        && name
            .bytes()
            .map(|byte| match byte {
                b'-' | b',' | b'.' | b'@' | b'/' | b'+' | b'%' => b'_',
                _ => byte.to_ascii_lowercase(),
            })
            .eq(argument.bytes())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for ParseError {}
