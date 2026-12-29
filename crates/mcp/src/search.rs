//! Finds operations from words, with BM25 over their names and texts.

use std::collections::HashMap;

use abracadapi_spec::Operation;

use crate::catalog::Entry;

/// Standard BM25 constants: how fast repeats stop counting, and how much a
/// long text is held back.
const REPEATS: f32 = 1.2;
const LENGTH: f32 = 0.6;
/// Words that say nothing about the operation.
const COMMON: [&str; 21] = [
    "a", "an", "the", "of", "to", "in", "on", "for", "by", "with", "and", "or", "is", "are", "be",
    "this", "that", "from", "my", "all", "i",
];
/// People and documents use different words for the same action.
const SYNONYMS: [(&str, &str); 14] = [
    ("get", "read"),
    ("retrieve", "read"),
    ("fetch", "read"),
    ("show", "read"),
    ("view", "read"),
    ("find", "search"),
    ("add", "create"),
    ("new", "create"),
    ("make", "create"),
    ("edit", "update"),
    ("change", "update"),
    ("modify", "update"),
    ("remove", "delete"),
    ("destroy", "delete"),
];

#[derive(Debug, Default)]
pub struct Index {
    /// For each word, the entries that have it and with what weight.
    words: HashMap<String, Vec<(usize, f32)>>,
    lengths: Vec<f32>,
    /// The words of each summary: an operation that is only about what was asked
    /// goes before one that also mentions it.
    subjects: Vec<Vec<String>>,
    average: f32,
}

impl Index {
    pub fn new(entries: &[Entry]) -> Self {
        let mut index = Self::default();
        for (position, entry) in entries.iter().enumerate() {
            let weights = weigh(&entry.operation);
            index.lengths.push(weights.values().sum());
            index.subjects.push(split(&entry.operation.summary));
            for (word, weight) in weights {
                index.words.entry(word).or_default().push((position, weight));
            }
        }
        index.average = index.lengths.iter().sum::<f32>() / to_f32(entries.len().max(1));
        index
    }

    /// The positions of the best entries, best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<usize> {
        let mut scores: HashMap<usize, f32> = HashMap::new();
        let mut asked = split(query);
        asked.sort();
        asked.dedup();
        for (word, found) in asked.iter().filter_map(|word| self.words.get_key_value(word)) {
            debug_assert!(!word.is_empty());
            let (with, without) = (to_f32(found.len()), to_f32(self.lengths.len() - found.len()));
            let rarity = (1.0 + (without + 0.5) / (with + 0.5)).ln();
            for (position, weight) in found {
                let length = self.lengths.get(*position).copied().unwrap_or(1.0) / self.average;
                let damped = weight + REPEATS * (1.0 - LENGTH + LENGTH * length);
                let score = rarity * weight * (REPEATS + 1.0) / damped;
                *scores.entry(*position).or_default() += score;
            }
        }
        let weighed = |(position, score): (usize, f32)| {
            let subject = self.subjects.get(position).map_or(&[][..], Vec::as_slice);
            let asked_for = subject.iter().filter(|word| asked.contains(word)).count();
            let covered = to_f32(asked_for) / to_f32(subject.len().max(1));
            (position, score * (1.0 + covered))
        };
        let mut ranked: Vec<(usize, f32)> = scores.into_iter().map(weighed).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked.into_iter().take(limit).map(|(position, _)| position).collect()
    }
}

/// The words of an operation: the summary and the name say more than the text.
fn weigh(operation: &Operation) -> HashMap<String, f32> {
    let mut weights = HashMap::new();
    let mut add = |text: &str, weight: f32| {
        split(text).into_iter().for_each(|word| *weights.entry(word).or_default() += weight);
    };
    add(&operation.summary, 4.0);
    add(&operation.id, 2.0);
    // The last fixed part of the path is what the operation is about.
    let fixed = operation.path.split('/').filter(|part| !part.is_empty() && !part.contains('{'));
    let fixed: Vec<&str> = fixed.collect();
    fixed.iter().for_each(|part| add(part, 1.0));
    fixed.last().into_iter().for_each(|part| add(part, 2.0));
    operation.tags.iter().for_each(|tag| add(tag, 1.0));
    add(action(operation), 1.0);
    let start = operation.description.char_indices().nth(400).map_or(usize::MAX, |(at, _)| at);
    add(operation.description.get(..start).unwrap_or(&operation.description), 0.4);
    weights
}

/// What the method does, in the words people search with.
fn action(operation: &Operation) -> &'static str {
    match operation.method.as_str() {
        // The path of one thing ends in its id.
        "GET" | "HEAD" if operation.path.ends_with('}') => "read",
        "GET" | "HEAD" => "read list",
        "POST" => "create",
        "PUT" | "PATCH" => "update",
        "DELETE" => "delete",
        _ => "",
    }
}

/// `listPetsByOwner` gives `list`, `pet`, `owner`.
fn split(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut previous = ' ';
    for c in text.chars() {
        let starts = c.is_uppercase() && previous.is_lowercase();
        if !c.is_alphanumeric() || starts {
            words.push(String::new());
        }
        if let (true, Some(word)) = (c.is_alphanumeric(), words.last_mut()) {
            word.extend(c.to_lowercase());
        }
        previous = c;
    }
    let useful = words.into_iter().filter(|word| !word.is_empty());
    useful.filter(|word| !COMMON.contains(&word.as_str())).map(|word| root(&word)).collect()
}

/// `customers` and `customer` are one word, and so are `add` and `create`.
fn root(word: &str) -> String {
    let single = match word {
        _ if word.len() < 4 || word.ends_with("ss") || word.ends_with("us") => word.to_owned(),
        _ if word.ends_with("ies") => format!("{}y", word.trim_end_matches("ies")),
        _ => word.strip_suffix('s').unwrap_or(word).to_owned(),
    };
    let same = SYNONYMS.iter().find(|(from, _)| *from == single);
    same.map_or(single, |(_, to)| (*to).to_owned())
}

#[expect(clippy::cast_precision_loss, reason = "counts of operations are small")]
fn to_f32(count: usize) -> f32 {
    count as f32
}
