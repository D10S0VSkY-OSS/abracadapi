//! Writes a folder, and only one that is ours.

use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::recipe::Recipe;

/// How the folder was written, and the files that are ours.
const MARKER: &str = ".abracadapi";

/// The files of the last time. A folder with anything else is refused, because
/// writing there could destroy somebody's work.
pub fn old_files(out: &Path) -> Result<Vec<PathBuf>> {
    if out.join(MARKER).exists() {
        let inside = |path: &PathBuf| path.components().all(|c| matches!(c, Component::Normal(_)));
        return Ok(marked(out, "files")?.iter().map(PathBuf::from).filter(inside).collect());
    }
    let is_free = !out.exists() || fs::read_dir(out).is_ok_and(|mut items| items.next().is_none());
    if !is_free {
        bail!("{} has files that abracadapi did not write: choose another folder", out.display());
    }
    Ok(Vec::new())
}

/// The words that wrote the folder, or nothing when it is not ours.
pub fn recipe(folder: &Path) -> Result<Option<Vec<String>>> {
    folder.join(MARKER).exists().then(|| marked(folder, "recipe")).transpose()
}

fn marked(folder: &Path, key: &str) -> Result<Vec<String>> {
    let path = folder.join(MARKER);
    let text = fs::read_to_string(&path)?;
    let all: Value = serde_json::from_str(&text)
        .with_context(|| format!("{} is damaged: delete the folder", path.display()))?;
    let words = all.get(key).and_then(Value::as_array).into_iter().flatten();
    Ok(words.filter_map(Value::as_str).map(str::to_owned).collect())
}

pub fn write(
    out: &Path,
    files: &BTreeMap<PathBuf, String>,
    old: &[PathBuf],
    recipe: &Recipe,
    version: Option<&str>,
) -> Result<()> {
    for (name, text) in files {
        let path = out.join(name);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
    }
    for name in old.iter().filter(|name| !files.contains_key(*name)) {
        // It may be gone already, and then there is nothing to do.
        let _ = fs::remove_file(out.join(name));
    }
    // With the same bars in every system, so that the file does not change with it.
    let names = files.keys().map(|name| name.to_string_lossy().replace('\\', "/"));
    let mut mark = json!({ "recipe": recipe.words(), "files": names.collect::<Vec<_>>() });
    if let (Some(all), Some(version)) = (mark.as_object_mut(), version) {
        // What the workflow that publishes reads.
        all.insert("version".to_owned(), version.into());
    }
    fs::write(out.join(MARKER), format!("{mark:#}\n"))?;
    Ok(())
}
