//! Breaks lines where the formatter of the language would.

use unicode_width::UnicodeWidthStr;

const WIDTH: usize = 80;
const TAB: usize = 2;

/// Text with the places where it may break.
#[derive(Debug, Clone)]
pub enum Doc {
    Text(String),
    /// A space, or a new line when its group does not fit.
    Line,
    /// Nothing, or a new line.
    Soft,
    /// Text that only appears when its group does not fit.
    IfBroken(&'static str),
    /// One more level in its new lines.
    Indent(Vec<Doc>),
    /// Breaks all its places or none.
    Group(Vec<Doc>),
}

struct Item<'a> {
    doc: &'a Doc,
    tabs: usize,
    is_broken: bool,
}

pub fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

/// Whether these parts fit in one line after `tabs`.
pub fn fit(parts: &[Doc], tabs: usize) -> bool {
    fits(parts, &[], tabs * TAB)
}

/// Whether these parts take half a line at most.
pub fn is_short(parts: &[Doc]) -> bool {
    fits(parts, &[], WIDTH / 2)
}

/// The text of these parts, written after `tabs`. Those that are not in a group break.
pub fn render(parts: &[Doc], tabs: usize) -> String {
    let mut out = "\t".repeat(tabs);
    let mut column = tabs * TAB;
    let mut stack = Vec::new();
    push(&mut stack, parts, tabs, true);
    while let Some(Item { doc, tabs, is_broken }) = stack.pop() {
        match doc {
            Doc::Text(text) => {
                out.push_str(text);
                column += text.width();
            }
            Doc::IfBroken(text) if is_broken => {
                out.push_str(text);
                column += text.width();
            }
            Doc::Line | Doc::Soft if is_broken => {
                out.push('\n');
                out.push_str(&"\t".repeat(tabs));
                column = tabs * TAB;
            }
            Doc::Line => {
                out.push(' ');
                column += 1;
            }
            Doc::Soft | Doc::IfBroken(_) => {}
            Doc::Indent(parts) => push(&mut stack, parts, tabs + 1, is_broken),
            Doc::Group(parts) => {
                let is_broken = !fits(parts, &stack, column);
                push(&mut stack, parts, tabs, is_broken);
            }
        }
    }
    out
}

fn push<'a>(stack: &mut Vec<Item<'a>>, parts: &'a [Doc], tabs: usize, is_broken: bool) {
    stack.extend(parts.iter().rev().map(|doc| Item { doc, tabs, is_broken }));
}

/// `name: value,` with the value in the next line when it does not fit.
pub fn property(name: &str, value: String, tabs: usize) -> String {
    // The formatter never does it after a name this short.
    let space = if name.width() <= 4 { text(" ") } else { Doc::Line };
    let value = Doc::Group(vec![Doc::Indent(vec![space, text(value)])]);
    render(&[text(format!("{name}:")), value, text(",")], tabs) + "\n"
}

/// Whether the parts in one line, and what follows until the next break, fit.
fn fits(parts: &[Doc], rest: &[Item], column: usize) -> bool {
    let mut stack: Vec<(&Doc, bool)> = rest.iter().map(|item| (item.doc, item.is_broken)).collect();
    stack.extend(parts.iter().rev().map(|doc| (doc, false)));
    let mut column = column;
    while let Some((doc, is_broken)) = stack.pop() {
        match doc {
            Doc::Text(text) => column += text.width(),
            Doc::Line | Doc::Soft if is_broken => return column <= WIDTH,
            Doc::Line => column += 1,
            Doc::IfBroken(text) if is_broken => column += text.width(),
            Doc::Soft | Doc::IfBroken(_) => {}
            Doc::Indent(parts) => stack.extend(parts.iter().rev().map(|doc| (doc, is_broken))),
            Doc::Group(parts) => stack.extend(parts.iter().rev().map(|doc| (doc, is_broken))),
        }
        if column > WIDTH {
            return false;
        }
    }
    true
}
