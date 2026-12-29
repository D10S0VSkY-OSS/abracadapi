//! Text of the document inside generated code, and the way in which `gofmt` puts it.
//! The document is not trusted: it must not be able to close a string or a comment and
//! go on as code.

use abracadapi_spec::is_hidden;

const WIDTH: usize = 90;

/// `gofmt` finds no title in a line with one of these.
const NOT_IN_TITLES: [char; 20] = [
    ';', ':', '!', '?', '+', '*', '/', '=', '[', ']', '{', '}', '_', '^', '~', '%', '#', '@', '<',
    '>',
];

/// A Go string literal.
pub fn string(text: &str) -> String {
    let mut out = "\"".to_owned();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if is_hidden(c) || is_format(c) => {
                out.push_str(&format!("\\U{:08x}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out + "\""
}

/// Other characters that change how text is shown.
fn is_format(c: char) -> bool {
    let ranges = [0x600..=0x605, 0xfff9..=0xfffb, 0x1_d173..=0x1_d17a, 0xe_0001..=0xe_007f];
    let c = u32::from(c);
    matches!(c, 0xad | 0x61c | 0x6dd | 0x70f | 0x180e) || ranges.iter().any(|all| all.contains(&c))
}

/// A comment with these paragraphs. Each line starts with `// `, so none of them can be
/// a directive.
pub fn comment(parts: &[String], indent: &str) -> String {
    let parts: Vec<String> =
        parts.iter().filter(|part| !part.is_empty()).map(|part| clean(part)).collect();
    let mut out = String::new();
    for (at, part) in parts.iter().enumerate() {
        if at > 0 {
            out.push_str(&format!("{indent}//\n"));
        }
        // `gofmt` takes a paragraph without a full stop for a title.
        let is_title =
            at + 1 < parts.len() && !part.contains(NOT_IN_TITLES) && !part.ends_with('.');
        let part = if is_title { format!("{part}.") } else { part.clone() };
        wrap(&part).iter().for_each(|line| out.push_str(&format!("{indent}// {line}\n")));
    }
    out
}

/// `gofmt` changes two quotes for a curved one.
fn clean(text: &str) -> String {
    let mut text = text.to_owned();
    for (quotes, one) in [("``", "`"), ("''", "'")] {
        while text.contains(quotes) {
            text = text.replace(quotes, one);
        }
    }
    text
}

/// Lines where none looks like a list, a title, a link or a build tag, which `gofmt`
/// would write in another way.
fn wrap(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        match lines.last_mut() {
            Some(line) if line.chars().count() + word.chars().count() < WIDTH || is_mark(word) => {
                line.push(' ');
                line.push_str(word);
            }
            Some(_) => lines.push(word.to_owned()),
            None if is_mark(word) => lines.push(format!("({word})")),
            None => lines.push(word.to_owned()),
        }
    }
    lines
}

fn is_mark(word: &str) -> bool {
    let is_number = word.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_digit());
    word.starts_with(['-', '*', '+', '#', '[', '•']) || is_number
}

/// Lines of code in columns, as `gofmt` aligns them. A comment starts a new block.
#[derive(Default)]
pub struct Table {
    out: String,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn row(&mut self, about: &str, cells: Vec<String>) {
        if !about.is_empty() {
            self.flush();
            self.out.push_str(&comment(&[about.to_owned()], "\t"));
        }
        self.rows.push(cells);
    }

    pub fn finish(mut self) -> String {
        self.flush();
        self.out
    }

    fn flush(&mut self) {
        let rows = std::mem::take(&mut self.rows);
        let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
        let width = |at: usize| {
            let cells = rows.iter().filter(|row| row.len() > at + 1).filter_map(|row| row.get(at));
            cells.map(|cell| cell.chars().count()).max().unwrap_or_default()
        };
        let widths: Vec<usize> = (0..columns).map(width).collect();
        for row in &rows {
            let last = row.len().saturating_sub(1);
            self.out.push('\t');
            for (at, (cell, width)) in row.iter().zip(&widths).enumerate() {
                self.out.push_str(cell);
                let gap = if at == last { 0 } else { width + 1 - cell.chars().count() };
                self.out.push_str(&" ".repeat(gap));
            }
            self.out.push('\n');
        }
    }
}

/// Whether the code, and not a comment or a string, has this word.
pub fn mentions(code: &str, word: &str) -> bool {
    let lines = code.lines().filter(|line| !line.trim_start().starts_with("//"));
    lines
        .map(|line| line.split(['"', '`']).next().unwrap_or_default())
        .any(|line| line.contains(word))
}

/// A whole file with the imports that its code needs.
pub fn file(package: &str, code: &str) -> String {
    let all = [
        ("context", "context."),
        ("encoding/json", "json."),
        ("io", "io."),
        ("iter", "iter."),
        ("time", "time."),
    ];
    let used = all.iter().filter(|(_, mark)| mentions(code, mark));
    let used: Vec<String> = used.map(|(name, _)| format!("\"{name}\"")).collect();
    let imports = match used.as_slice() {
        [] => String::new(),
        [one] => format!("import {one}\n\n"),
        all => format!("import (\n\t{}\n)\n\n", all.join("\n\t")),
    };
    format!("{HEADER}package {package}\n\n{imports}{code}")
}

/// The line by which the tools of Go know that nobody edits the file.
pub const HEADER: &str = "// Code generated by abracadapi. DO NOT EDIT.\n\n";
