//! What changed between two versions of an API, for the programs that call it.

mod operations;
mod report;
#[cfg(test)]
mod tests;
mod types;

pub use operations::compare;
pub use report::{next_version, report};

/// From the most to the least important.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// A program that works today may stop working.
    Breaking,
    /// Something that can be used and could not before.
    New,
    /// Worth knowing, with nothing to do.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub level: Level,
    /// In Markdown: "`items.get` was removed"
    pub text: String,
}

/// A name of the document between backticks, where it can only be text.
fn code(name: &str) -> String {
    let clean = |c: char| if c == '`' || c.is_control() { ' ' } else { c };
    format!("`{}`", name.chars().map(clean).collect::<String>())
}
