pub mod client;
pub mod daemon;

pub use client::{execute_direct, maybe_execute, route_search, SearchRoute};

use anyhow::{anyhow, Result};
use std::path::Path;

pub(crate) fn normalize_rel_path(raw: &str) -> Option<String> {
    let normalized = raw.trim().replace('\\', "/");
    if normalized.starts_with('/') {
        return None;
    }
    let parts: Vec<_> = normalized
        .split('/')
        .filter(|s| !matches!(*s, "" | "."))
        .collect();
    if parts.contains(&"..") {
        return None;
    }
    match parts.as_slice() {
        ["Assets" | "Packages", ..] | ["Library", "PackageCache", ..] => Some(parts.join("/")),
        _ => None,
    }
}

pub(crate) fn normalize_rel_or_abs_path(root: &Path, raw: &str) -> Result<String> {
    let path = Path::new(raw);
    let relative = if path.is_absolute() {
        // Resolve the existing ancestor for creates as well as existing files.
        let ancestor = path
            .ancestors()
            .find(|p| p.exists())
            .ok_or_else(|| anyhow!("path must be under project root"))?;
        let absolute = ancestor.canonicalize()?.join(path.strip_prefix(ancestor)?);
        absolute
            .strip_prefix(root.canonicalize()?)
            .map_err(|_| anyhow!("path must be under project root"))?
            .to_string_lossy()
            .into_owned()
    } else {
        raw.to_owned()
    };
    normalize_rel_path(&relative)
        .ok_or_else(|| anyhow!("path must start with Assets/, Packages/ or Library/PackageCache/"))
}
