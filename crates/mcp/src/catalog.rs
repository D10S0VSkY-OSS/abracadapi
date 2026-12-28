use std::collections::HashMap;

use anyhow::{Result, bail};
use api2sdk_spec::{Api, Operation};

use crate::{Options, arguments::Arguments, search::Index};

/// With more operations than this, the agent searches instead of reading a list.
const LISTED_AT_MOST: usize = 50;
/// The longest tool name that every client accepts.
const NAME_LENGTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolMode {
    /// One tool per operation when there are few, `search` when there are many.
    #[default]
    Auto,
    /// One tool per operation.
    All,
    /// Three tools: `search`, `describe` and `call`.
    Search,
}

/// An operation under the name that the agent uses.
#[derive(Debug)]
pub struct Entry {
    pub name: String,
    pub operation: Operation,
    pub arguments: Arguments,
}

/// The operations on offer. What is not here cannot be called.
#[derive(Debug)]
pub struct Catalog {
    pub api: Api,
    pub entries: Vec<Entry>,
    pub index: Index,
    pub searchable: bool,
    pub allow_path_slashes: bool,
    /// Operations left out because they write.
    pub hidden_writes: usize,
}

impl Catalog {
    pub fn new(mut api: Api, options: &Options) -> Result<Self> {
        let mut operations = std::mem::take(&mut api.operations);
        if !options.only.is_empty() {
            operations.retain(|op| op.tags.iter().any(|tag| options.only.contains(tag)));
        }
        let total = operations.len();
        operations.retain(|operation| options.allow_write || operation.is_read_only());
        let hidden_writes = total - operations.len();
        if operations.is_empty() {
            bail!(
                "there is nothing to serve: {hidden_writes} operations are hidden because they \
                 write (--allow-write shows them)"
            );
        }
        let mut names = Names::default();
        let entry = |operation: Operation| Entry {
            name: names.unique(&operation.id),
            arguments: Arguments::new(&operation),
            operation,
        };
        let entries: Vec<Entry> = operations.into_iter().map(entry).collect();
        let searchable = match options.mode {
            ToolMode::Auto => entries.len() > LISTED_AT_MOST,
            ToolMode::All => false,
            ToolMode::Search => true,
        };
        Ok(Self {
            index: Index::new(&entries),
            allow_path_slashes: options.allow_path_slashes,
            api,
            entries,
            searchable,
            hidden_writes,
        })
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }
}

/// Tool names: letters, digits, `_` and `-`, without repeats.
#[derive(Default)]
struct Names {
    seen: HashMap<String, usize>,
}

impl Names {
    fn unique(&mut self, id: &str) -> String {
        let clean = |c: char| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' };
        let mut name: String = id.chars().map(clean).take(NAME_LENGTH).collect();
        let count = self.seen.entry(name.clone()).or_default();
        *count += 1;
        if *count > 1 {
            let suffix = format!("_{count}");
            name.truncate(NAME_LENGTH - suffix.len());
            name.push_str(&suffix);
        }
        name
    }
}
