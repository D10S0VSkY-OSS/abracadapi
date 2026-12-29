//! Writes a skill (`SKILL.md` and its references) that teaches an agent to call
//! an API with `curl`. The agent reads one section of one file, not the document.

mod guide;
mod markdown;
mod section;

use std::{collections::BTreeMap, path::PathBuf};

use abracadapi_spec::{Api, Operation, without_accents};
use anyhow::{Result, bail};

/// The longest name in the specification of skills.
const NAME_LENGTH: usize = 64;

pub struct Skill<'a> {
    /// The same as its folder, as the specification asks.
    pub name: &'a str,
    pub base_url: &'a str,
    /// Operations left out because they write.
    pub hidden_writes: usize,
}

/// Lowercase letters and digits, in words joined with one hyphen.
pub fn slug(text: &str) -> String {
    let text = without_accents(text);
    let words = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    let name = words.collect::<Vec<_>>().join("-").to_ascii_lowercase();
    name.chars().take(NAME_LENGTH).collect::<String>().trim_end_matches('-').to_owned()
}

/// Every file of the skill, by its path inside the folder.
pub fn generate(api: &Api, skill: &Skill) -> Result<BTreeMap<PathBuf, String>> {
    if skill.name.is_empty() || slug(skill.name) != skill.name {
        bail!("a skill has the name of its folder, with only a-z, 0-9 and single hyphens");
    }
    if !markdown::is_plain_url(skill.base_url) {
        bail!("{:?} is not a plain http address: pass --base-url", skill.base_url);
    }
    let mut areas: BTreeMap<String, Vec<&Operation>> = BTreeMap::new();
    for operation in &api.operations {
        let area = Some(slug(operation.area())).filter(|area| !area.is_empty());
        areas.entry(area.unwrap_or_else(|| "other".to_owned())).or_default().push(operation);
    }
    let mut index = String::from("# Every operation\n\n");
    let mut files = BTreeMap::new();
    for (area, operations) in &areas {
        let mut text = format!("# {area}\n");
        for operation in operations {
            text.push_str(&section::write(&api.document, operation));
            index.push_str(&section::line(area, operation));
        }
        files.insert(PathBuf::from(format!("references/areas/{area}.md")), text);
    }
    files.insert(PathBuf::from("references/index.md"), index);
    files.insert(PathBuf::from("SKILL.md"), guide::write(api, skill, &areas));
    Ok(files)
}
