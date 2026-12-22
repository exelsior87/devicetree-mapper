use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use devicetree_mapper::Devicetree;

use crate::{macros::Lookup, render};

pub struct DtsFile {
    path: PathBuf,
    display_path: PathBuf,
    cached: Option<CachedTree>,
}

struct CachedTree {
    stamp: (SystemTime, u64),
    tree: Option<Devicetree>,
}

impl DtsFile {
    pub fn new(path: PathBuf, root: Option<&Path>) -> Self {
        let display_path = root
            .and_then(|root| path.strip_prefix(root).ok())
            .unwrap_or(&path)
            .to_path_buf();
        Self {
            path,
            display_path,
            cached: None,
        }
    }

    pub fn hover(&mut self, lookup: &Lookup) -> Option<String> {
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
        let id = lookup.resolve(tree)?;
        render::hover(tree, id, &self.display_path)
    }
}
