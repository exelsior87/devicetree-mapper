use std::fmt::Write;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::SystemTime;

use devicetree_mapper::Devicetree;

pub struct DtsFile {
    path: PathBuf,
    cached: Option<CachedTree>,
}

struct CachedTree {
    stamp: (SystemTime, u64),
    tree: Option<Devicetree>,
}

impl DtsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path, cached: None }
    }

    pub fn hover(&mut self, alias: &str) -> Option<String> {
        let metadata = match fs::metadata(&self.path) {
            Ok(metadata) if metadata.is_file() => metadata,
            Ok(_) => {
                self.cached = None;
                return None;
            }
            Err(error) => {
                self.cached = None;
                if error.kind() != ErrorKind::NotFound {
                    eprintln!("{}: {error}", self.path.display());
                }
                return None;
            }
        };
        let stamp = (metadata.modified().ok()?, metadata.len());
        if self
            .cached
            .as_ref()
            .is_none_or(|cached| cached.stamp != stamp)
        {
            let source = match fs::read_to_string(&self.path) {
                Ok(source) => source,
                Err(error) => {
                    eprintln!("{}: {error}", self.path.display());
                    return None;
                }
            };
            let tree = Devicetree::parse(&source)
                .inspect_err(|error| eprintln!("{}:{error}", self.path.display()))
                .ok();
            self.cached = Some(CachedTree { stamp, tree });
        }

        let tree = self.cached.as_ref()?.tree.as_ref()?;
        let id = tree.node_by_zephyr_alias(alias)?;
        let node = tree.node(id)?;
        let path = tree.path(id)?;
        let mut markdown = format!("**Devicetree** · `{path}`\n\n~~~dts\n");
        for label in &node.labels {
            write!(markdown, "{label}: ").unwrap();
        }
        writeln!(markdown, "{} {{", node.name).unwrap();
        for property in &node.properties {
            markdown.push_str("    ");
            for label in &property.labels {
                write!(markdown, "{label}: ").unwrap();
            }
            markdown.push_str(&property.name);
            if let Some(value) = &property.value {
                write!(markdown, " = {value}").unwrap();
            }
            markdown.push_str(";\n");
        }
        markdown.push_str("};\n~~~");
        Some(markdown)
    }
}
