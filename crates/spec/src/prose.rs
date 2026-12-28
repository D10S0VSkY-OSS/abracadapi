//! Descriptions of the document as short plain text.

/// Control characters, and those that change the order in which text is shown.
pub fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Plain words from a description: no HTML, one line per paragraph.
fn paragraphs(text: &str) -> Vec<String> {
    let mut plain = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.replace("\r\n", "\n").replace("</p>", "\n\n").chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if in_tag || (is_hidden(c) && c != '\n') => {}
            c => plain.push(c),
        }
    }
    let joined = plain.split("\n\n").map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "));
    joined.filter(|paragraph| !paragraph.is_empty()).collect()
}

/// The first paragraph, up to `limit` characters.
pub fn summary(text: &str, limit: usize) -> String {
    cut(paragraphs(text).into_iter().next().unwrap_or_default(), limit)
}

/// Every paragraph in one line, up to `limit` characters.
pub fn digest(text: &str, limit: usize) -> String {
    cut(paragraphs(text).join(" "), limit)
}

fn cut(text: String, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text;
    }
    let start: String = text.chars().take(limit).collect();
    let start = start.rsplit_once(' ').map_or(start.as_str(), |(start, _)| start);
    format!("{start}…")
}

/// The same letters without accents.
pub fn without_accents(text: &str) -> String {
    const PLAIN: &str = "AAAAAAACEEEEIIIIDNOOOOO_OUUUUYTsaaaaaaaceeeeiiiidnooooo_ouuuuyty";
    let fold = |c: char| {
        let at = u32::from(c).checked_sub(u32::from('À')).and_then(|at| usize::try_from(at).ok());
        at.and_then(|at| PLAIN.chars().nth(at)).unwrap_or(c)
    };
    text.chars().map(fold).collect()
}
