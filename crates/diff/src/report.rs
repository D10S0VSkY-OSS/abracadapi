use std::fmt::Write;

use crate::{Change, Level, code};

const TITLES: [(Level, &str); 3] =
    [(Level::Breaking, "Breaking"), (Level::New, "New"), (Level::Other, "Also")];

/// The changes in Markdown, with the version that follows. `old` and `new` are the
/// versions that the documents say.
pub fn report(changes: &[Change], old: &str, new: &str) -> String {
    let Some(worst) = changes.iter().map(|change| change.level).min() else {
        return "Nothing changes for the programs that call this API.\n".to_owned();
    };
    let mut text = match next(old, worst) {
        Some(next) if next == new || padded(new).as_deref() == Some(&next) => {
            format!("Next version: **{next}**, as the document says.\n")
        }
        Some(next) => {
            format!("Next version: **{next}**. The document says {}.\n", code(new))
        }
        None => format!("This is a **{}** version.\n", kind(worst)),
    };
    for (level, title) in TITLES {
        let mut some = changes.iter().filter(|change| change.level == level).peekable();
        if some.peek().is_some() {
            let _ = writeln!(text, "\n### {title}\n");
        }
        some.for_each(|change| {
            let _ = writeln!(text, "- {}", change.text);
        });
    }
    text
}

fn kind(level: Level) -> &'static str {
    match level {
        Level::Breaking => "major",
        Level::New => "minor",
        Level::Other => "patch",
    }
}

/// The version of a package after these changes. `said` is the one that the new document
/// says when it is not the old one, and it counts when it is higher.
pub fn next_version(changes: &[Change], current: &str, said: Option<&str>) -> Option<String> {
    let worst = changes.iter().map(|change| change.level).min()?;
    let [next, said] = [next(current, worst)?, said.and_then(padded).unwrap_or_default()];
    Some(if numbers(&said) > numbers(&next) { said } else { next })
}

/// The version after `old`. Before 1.0, what breaks raises the second number.
fn next(old: &str, level: Level) -> Option<String> {
    let [major, minor, patch] = numbers(old)?;
    Some(match level {
        Level::Breaking if major > 0 => format!("{}.0.0", major.checked_add(1)?),
        Level::Breaking | Level::New => format!("{major}.{}.0", minor.checked_add(1)?),
        Level::Other => format!("{major}.{minor}.{}", patch.checked_add(1)?),
    })
}

/// `2.1` as `2.1.0`
fn padded(version: &str) -> Option<String> {
    let [major, minor, patch] = numbers(version)?;
    Some(format!("{major}.{minor}.{patch}"))
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut found = [0; 3];
    let mut parts = version.trim_start_matches('v').split('.');
    for (at, place) in found.iter_mut().enumerate() {
        match parts.next() {
            Some(part) => *place = part.parse().ok()?,
            None if at > 0 => break,
            None => return None,
        }
    }
    parts.next().is_none().then_some(found)
}
