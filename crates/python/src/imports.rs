use std::collections::BTreeSet;

use crate::classes::Side;

/// The import lines for the names in use.
pub fn imports(used: &BTreeSet<&'static str>, side: Side) -> String {
    let pick = |names: &[&'static str]| -> Vec<&str> {
        names.iter().copied().filter(|name| used.contains(name)).collect()
    };
    let mut standard = String::new();
    if used.contains("builtins.list") {
        standard.push_str("import builtins\n");
    }
    if used.iter().any(|name| name.starts_with("_dt.")) {
        standard.push_str("import datetime as _dt\n");
    }
    for (module, names) in [
        ("collections.abc", &["AsyncIterator", "Iterator", "Mapping", "Sequence"][..]),
        ("functools", &["cached_property"]),
        ("typing", &["TYPE_CHECKING", "Any", "Literal", "NotRequired", "TypedDict"][..]),
    ] {
        let names = pick(names);
        if !names.is_empty() {
            standard.push_str(&format!("from {module} import {}\n", names.join(", ")));
        }
    }
    let mut others = String::new();
    if side == Side::Output {
        let field = if used.contains("Field") { ", Field" } else { "" };
        others.push_str(&format!("from pydantic import BaseModel, ConfigDict{field}\n"));
    }
    if side == Side::Input && used.contains("Upload") {
        others.push_str("from ._values import Upload\n");
    }
    [standard, others].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n")
}

/// One import, in several lines when it does not fit in 100 columns.
pub fn import(indent: usize, module: &str, names: &[String]) -> String {
    let margin = " ".repeat(indent);
    let line = format!("{margin}from {module} import {}\n", names.join(", "));
    if line.len() <= 101 {
        return line;
    }
    let names: String = names.iter().map(|name| format!("{margin}    {name},\n")).collect();
    format!("{margin}from {module} import (\n{names}{margin})\n")
}
