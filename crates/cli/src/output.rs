//! Writes a folder, and only one that is ours.

use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail};

/// Lists what this tool wrote in the folder.
const MARKER: &str = ".api2sdk";

/// The files of the last time. A folder with anything else is refused, because
/// writing there could destroy somebody's work.
pub fn old_files(out: &Path) -> Result<Vec<PathBuf>> {
    if let Ok(list) = fs::read_to_string(out.join(MARKER)) {
        let inside = |path: &PathBuf| path.components().all(|c| matches!(c, Component::Normal(_)));
        return Ok(list.lines().map(PathBuf::from).filter(inside).collect());
    }
    let is_free = !out.exists() || fs::read_dir(out).is_ok_and(|mut items| items.next().is_none());
    if !is_free {
        bail!("{} has files that api2sdk did not write: choose another folder", out.display());
    }
    Ok(Vec::new())
}

pub fn write(out: &Path, files: &BTreeMap<PathBuf, String>, old: &[PathBuf]) -> Result<()> {
    for (name, text) in files {
        let path = out.join(name);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
    }
    for name in old.iter().filter(|name| !files.contains_key(*name)) {
        // It may be gone already, and then there is nothing to do.
        let _ = fs::remove_file(out.join(name));
    }
    let list: String = files.keys().map(|name| format!("{}\n", name.display())).collect();
    fs::write(out.join(MARKER), list)?;
    Ok(())
}
