//! The start of a file: what it imports.

use std::collections::BTreeSet;

use super::Module;
use crate::layout;

pub(super) fn write(about: &str, module: &Module) -> String {
    let uses = imports(&module.uses);
    let gap = if uses.is_empty() { "" } else { "\n" };
    format!("//! {about}\n{gap}{uses}{}", module.text)
}

/// The `use` lines for these names.
pub fn imports(uses: &BTreeSet<&'static str>) -> String {
    let pick = |module: &str, names: &[&'static str]| {
        let used: Vec<_> = names.iter().copied().filter(|name| uses.contains(name)).collect();
        layout::import(module, &used)
    };
    let own = ["Events", "File", "Page", "Result", "http::agrees", "models", "params"];
    let groups = [
        pick("std::collections", &["BTreeMap"]),
        pick("serde", &["Deserialize", "Deserializer", "Serialize"])
            + &pick("serde_json", &["Map", "Value"]),
        pick("crate", &own),
        pick("crate::http", &["Call", "Form", "Http", "Method", "Style", "segment"]),
    ];
    let [standard, others, own, http] = groups;
    // One alone that is a type goes before the modules.
    let is_first = own.lines().all(|line| !line.contains('{') && !line.contains("::m"));
    let own = if is_first { own + &http } else { http + &own };
    let groups = [standard, others, own];
    groups.into_iter().filter(|group| !group.is_empty()).collect::<Vec<_>>().join("\n")
}
