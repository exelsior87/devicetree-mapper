use std::cmp::Reverse;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use tower_lsp::lsp_types::MessageType;

pub fn select_dts(
    root: Option<&Path>,
    configured_build: Option<&str>,
    log: &mut Vec<(MessageType, String)>,
) -> Option<PathBuf> {
    if let Some(configured_build) = configured_build {
        log.push((
            MessageType::INFO,
            format!("Using configured buildDirectory: {configured_build}"),
        ));
        let build = Path::new(configured_build);
        let build = if build.is_absolute() {
            build.to_path_buf()
        } else if let Some(root) = root {
            root.join(build)
        } else {
            log.push((
                MessageType::WARNING,
                "Cannot resolve relative buildDirectory without a workspace root.".into(),
            ));
            return None;
        };
        let dts = dts_path(&build);
        if dts.is_file() {
            log.push((
                MessageType::INFO,
                format!("Selected DTS: {}", dts.display()),
            ));
        } else {
            log.push((
                MessageType::WARNING,
                format!("Configured DTS is unavailable: {}", dts.display()),
            ));
        }
        return Some(dts);
    }

    let Some(root) = root else {
        log.push((
            MessageType::WARNING,
            "buildDirectory is not configured and no workspace root is available for automatic DTS selection.".into(),
        ));
        return None;
    };
    let build = root.join("build");
    log.push((
        MessageType::INFO,
        format!(
            "buildDirectory is not configured. Searching {} for DTS candidates and comparing ELF modification times.",
            build.display()
        ),
    ));

    let default_dts = dts_path(&build);
    let mut candidates = vec![default_dts.clone()];
    match fs::read_dir(&build) {
        Ok(entries) => candidates.extend(
            entries
                .filter_map(Result::ok)
                .map(|entry| dts_path(&entry.path())),
        ),
        Err(error) if error.kind() != ErrorKind::NotFound => log.push((
            MessageType::WARNING,
            format!("Cannot scan {}: {error}", build.display()),
        )),
        Err(_) => {}
    }
    candidates.sort_unstable();

    let selected = candidates
        .into_iter()
        .filter(|dts| dts.is_file())
        .map(|dts| {
            let (modified, basis) = candidate_modified(&dts);
            log.push((
                MessageType::INFO,
                format!("DTS candidate: {} ({basis})", dts.display()),
            ));
            (modified, Reverse(dts))
        })
        .max();

    if let Some((_, Reverse(dts))) = selected {
        log.push((
            MessageType::INFO,
            format!("Selected DTS: {}", dts.display()),
        ));
        Some(dts)
    } else {
        log.push((
            MessageType::WARNING,
            format!(
                "No DTS candidates found. Waiting for the default DTS at {}. Restart the language server after building to a different directory.",
                default_dts.display()
            ),
        ));
        Some(default_dts)
    }
}

fn dts_path(build: &Path) -> PathBuf {
    build.join("zephyr").join("zephyr.dts")
}

fn candidate_modified(dts: &Path) -> (Option<SystemTime>, String) {
    let zephyr = dts
        .parent()
        .expect("DTS candidates have a parent directory");
    let config = fs::read_to_string(zephyr.join(".config")).unwrap_or_default();
    let kernel_name = config
        .lines()
        .find_map(|line| line.strip_prefix("CONFIG_KERNEL_BIN_NAME=\""))
        .and_then(|value| value.strip_suffix('"'))
        .filter(|name| {
            Path::new(name)
                .file_name()
                .is_some_and(|file| file == *name)
        })
        .unwrap_or("zephyr");
    let elf = zephyr.join(format!("{kernel_name}.elf"));
    if let Some(modified) = file_modified(&elf) {
        return (Some(modified), format!("using ELF {}", elf.display()));
    }
    (
        file_modified(dts),
        format!(
            "ELF unavailable at {}, using DTS modification time",
            elf.display()
        ),
    )
}

fn file_modified(path: &Path) -> Option<SystemTime> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    metadata.modified().ok()
}
