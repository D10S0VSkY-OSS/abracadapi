//! The command that wrote something, kept next to it so that `update` can repeat it.

use std::path::{Component, Path, PathBuf, absolute};

/// The words of a command without `--out`, with the document relative to what it wrote.
pub struct Recipe(Vec<String>);

impl Recipe {
    pub fn new(command: &str, document: &Path, out: &Path) -> Self {
        let words = beside(document, out).map(|document| vec![command.to_owned(), document]);
        Self(words.unwrap_or_default())
    }

    pub fn with(mut self, option: &str, value: Option<&str>) -> Self {
        // Together, so that a value that starts with `-` is still a value.
        self.push(value.map(|value| format!("{option}={value}")));
        self
    }

    pub fn with_flag(mut self, option: &str, is_there: bool) -> Self {
        self.push(is_there.then(|| option.to_owned()));
        self
    }

    /// A file, relative like the document. Without its place, nothing can be repeated.
    pub fn with_file(mut self, option: &str, file: Option<&Path>, out: &Path) -> Self {
        let Some(file) = file else { return self };
        let Some(file) = beside(file, out) else { return Self(Vec::new()) };
        self.push(Some(format!("{option}={file}")));
        self
    }

    pub fn with_choice(mut self, only: &[String], allow_write: bool) -> Self {
        only.iter().for_each(|tag| self.push(Some(format!("--only={tag}"))));
        self.push(allow_write.then(|| "--allow-write".to_owned()));
        self
    }

    pub fn words(&self) -> Vec<String> {
        self.0.clone()
    }

    fn push(&mut self, word: Option<String>) {
        if !self.0.is_empty() {
            self.0.extend(word);
        }
    }
}

/// `../openapi.json`. Nothing for standard input, or when both share only the root of the
/// disk: that would write the folders of this machine in something that is shared.
fn beside(document: &Path, out: &Path) -> Option<String> {
    if document.as_os_str() == "-" {
        return None;
    }
    let (document, out) = (clean(document)?, clean(out)?);
    let is_same = |(one, other): &(Component, Component)| one == other;
    let shared: Vec<_> =
        document.components().zip(out.components()).take_while(is_same).map(|(c, _)| c).collect();
    shared.iter().find(|part| matches!(part, Component::Normal(_)))?;
    let up = out.components().skip(shared.len()).map(|_| "..".to_owned());
    let down = document.components().skip(shared.len());
    let down = down.map(|part| part.as_os_str().to_string_lossy().into_owned());
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

/// An absolute path without `..`.
pub fn clean(path: &Path) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for part in absolute(path).ok()?.components() {
        match part {
            Component::ParentDir => {
                clean.pop();
            }
            part => clean.push(part),
        }
    }
    Some(clean)
}
