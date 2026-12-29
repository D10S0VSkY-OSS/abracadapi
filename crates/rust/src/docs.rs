//! Doc comments. `rustdoc` reads them as Markdown, so the marks that descriptions
//! have by chance are escaped.

/// `///` lines with these paragraphs.
pub fn docs(parts: &[String], indent: usize) -> String {
    comment(parts, &format!("{}///", " ".repeat(indent)))
}

/// The same with another mark: `//!` for a whole file.
pub fn comment(parts: &[String], mark: &str) -> String {
    let paragraphs = parts.iter().filter(|part| !part.trim().is_empty());
    let paragraphs = paragraphs.map(|part| {
        let lines = wrap(&words(part), 99 - mark.len());
        lines.iter().map(|line| format!("{mark} {line}\n")).collect::<String>()
    });
    paragraphs.collect::<Vec<_>>().join(&format!("{mark}\n"))
}

/// A piece of code inside a description.
pub fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'").split_whitespace().collect::<Vec<_>>().join(" "))
}

fn wrap(words: &[String], width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words {
        match lines.last_mut() {
            Some(line) if line.chars().count() + word.chars().count() < width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(start(word)),
        }
    }
    lines
}

/// At the start of a line some marks would make a list, a title or a table.
fn start(word: &str) -> String {
    let number = word.trim_start_matches(|c: char| c.is_ascii_digit());
    if word.starts_with(['-', '+', '*', '#', '=', '|', '~', ':', '>']) {
        return format!("\\{word}");
    }
    match word.len() - number.len() {
        digits if digits > 0 && number.starts_with(['.', ')']) => {
            format!("{}\\{number}", word.get(..digits).unwrap_or_default())
        }
        _ => word.to_owned(),
    }
}

/// The words of a paragraph. A piece of code counts as one, so that it stays in a line.
fn words(text: &str) -> Vec<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = plain_links(&text);
    let is_even = text.matches('`').count().is_multiple_of(2);
    if !is_even || text.contains("``") {
        text = text.replace('`', "'");
    }
    let mut joined = String::new();
    for (at, piece) in text.split('`').enumerate() {
        if at % 2 == 1 {
            joined.push_str(&format!("`{}`", piece.trim().replace(' ', "\u{1}")));
        } else {
            joined.push_str(piece);
        }
    }
    let words = joined.split(' ').filter(|word| !word.is_empty());
    words.map(|word| escape_word(word).replace('\u{1}', " ")).collect()
}

/// `[text](url)` as `text (url)`.
fn plain_links(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("](") {
        let link = before.rsplit_once('[').zip(after.split_once(')'));
        match link.filter(|(_, (url, _))| !url.contains(' ')) {
            Some(((start, name), (url, end))) => {
                out.push_str(&format!("{start}{name} ({url})"));
                rest = end;
            }
            None => {
                out.push_str(before);
                out.push_str("] (");
                rest = after;
            }
        }
    }
    out + rest
}

fn escape_word(word: &str) -> String {
    let pieces = word.split('`').enumerate();
    let pieces = pieces.map(|(at, piece)| match at % 2 {
        1 => format!("`{piece}`"),
        _ => escape_outside(piece),
    });
    pieces.collect()
}

fn escape_outside(text: &str) -> String {
    let address = ["https://", "http://"].iter().filter_map(|start| text.find(start)).min();
    if let Some((before, rest)) = address.and_then(|at| text.split_at_checked(at)) {
        let end = rest.find(['<', '>', '"', '\'', ')', ']', ',', ';', '\\', '*']);
        let url = rest.get(..end.unwrap_or(rest.len())).unwrap_or(rest);
        let url = url.trim_end_matches(['.', ':', '!', '?']);
        let after = rest.get(url.len()..).unwrap_or_default();
        // Only the start of an address is not one.
        let url = if url.ends_with('/') && url.len() < 9 {
            url.replace("//", "")
        } else {
            format!("<{url}>")
        };
        return format!("{}{url}{}", escape_marks(before), escape_outside(after));
    }
    escape_marks(text)
}

fn escape_marks(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, '\\' | '[' | ']' | '<') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::docs;

    fn one(text: &str) -> String {
        docs(&[text.to_owned()], 0)
    }

    #[test]
    fn marks_do_not_become_markdown() {
        assert_eq!(one("a [b] <c>\\"), "/// a \\[b\\] \\<c>\\\\\n");
        assert_eq!(one("- a"), "/// \\- a\n");
        assert_eq!(one("> a"), "/// \\> a\n");
        assert_eq!(one("1. a"), "/// 1\\. a\n");
        assert_eq!(one("one ` alone"), "/// one ' alone\n");
        assert_eq!(one("see `a [b]` *now*"), "/// see `a [b]` *now*\n");
    }

    #[test]
    fn addresses_are_links() {
        assert_eq!(one("see https://a.test/b."), "/// see <https://a.test/b>.\n");
        assert_eq!(one("[docs](https://a.test)"), "/// docs (<https://a.test>)\n");
    }

    #[test]
    fn long_lines_are_cut() {
        let text = one(&"word ".repeat(40));
        assert!(text.lines().all(|line| line.len() <= 100));
        assert_eq!(text.lines().count(), 3);
    }
}
