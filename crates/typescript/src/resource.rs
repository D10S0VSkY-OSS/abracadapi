//! One file of operations: a class, and the types that only its methods use.

use std::collections::BTreeSet;

use abracadapi_plan::{Group, Scope, camel, pascal};

use crate::{
    layout::{Doc, fit, render, text},
    method::{Method, Places},
    names,
    types::{Place, Side, Types, types_import},
};

/// A group of operations as the client shows it.
pub struct Resource {
    pub attribute: String,
    pub class: String,
    /// Its file, without the end.
    pub file: String,
    /// A call for the README, and whether it gives a list.
    pub example: Option<(String, bool)>,
    pub text: String,
    /// Those inside it.
    pub groups: Vec<Resource>,
}

impl Resource {
    /// It and those inside it, at any depth.
    pub fn all(&self) -> Vec<&Self> {
        std::iter::once(self).chain(self.groups.iter().flat_map(Self::all)).collect()
    }

    /// Who has the group makes it like this.
    pub fn start(&self) -> String {
        let field = format!("this.{} =", self.attribute);
        let new = format!("new {}(", self.class);
        let argument = Doc::Indent(vec![Doc::Soft, text("client"), Doc::IfBroken(",")]);
        let end = [Doc::Group(vec![argument, Doc::Soft]), text(");")];
        let together = [vec![text(format!("{field} {new}"))], end.to_vec()].concat();
        // The class goes to the next line only when even its name does not fit.
        if fit(&together, 2) || fit(together.get(..1).unwrap_or_default(), 2) {
            return render(&together, 2) + "\n";
        }
        let start = render(&[text(field)], 2);
        format!("{start}\n{}\n", render(&[vec![text(new)], end.to_vec()].concat(), 3))
    }

    pub fn new(attribute: String, group: Group, files: &mut Scope, types: &mut Types) -> Self {
        let name = pascal(&group.name);
        let mut places = Places {
            output: Place::new(Side::Output, true),
            input: Place::new(Side::Input, true),
            returns: None,
        };
        let class = types.unique(&format!("{name}Resource"), &places.output);
        let mut taken = names::of_class();
        let methods: Vec<Method> = group
            .methods
            .into_iter()
            .map(|named| {
                let method = taken.unique(&camel(&named.name));
                Method::new(method, named, &name, types)
            })
            .collect();
        let (mut declared, mut code) = (String::new(), String::new());
        for method in &methods {
            let (types, written) = method.write(&name, types, &mut places);
            declared.push_str(&types);
            code.push('\n');
            code.push_str(&written);
        }
        let file = files.unique(&names::kebab(&group.name));
        let inside = |one: Group| Self::new(taken.unique(&camel(&one.label)), one, files, types);
        let groups: Vec<Self> = group.groups.into_iter().map(inside).collect();
        let (mut fields, mut starts) = (String::new(), String::new());
        if !methods.is_empty() {
            fields.push_str("\treadonly #client: Connection;\n");
            starts.push_str("\t\tthis.#client = client;\n");
        }
        fields.extend(groups.iter().map(Self::field));
        starts.extend(groups.iter().map(Self::start));
        let helpers = methods.iter().flat_map(Method::helpers).collect();
        let text = format!(
            "/** The operations of `{}`. */\n\n{}{}{declared}\nexport class {class} {{\n\
             {fields}\n\tconstructor(client: Connection) {{\n{starts}\t}}\n{code}}}\n",
            group.name,
            imports(&helpers, &places, !methods.is_empty()),
            import_all(&groups, "."),
        );
        let example = methods.iter().find_map(Method::example);
        let example = example.map(|(name, is_list)| (format!("{name}()"), is_list));
        let example = example.or_else(|| groups.iter().find_map(|one| one.example.clone()));
        let example = example.map(|(call, is_list)| (format!("{attribute}.{call}"), is_list));
        Self { attribute, class, file, example, text, groups }
    }

    pub fn field(&self) -> String {
        format!("\treadonly {}: {};\n", self.attribute, self.class)
    }
}

/// The imports of these groups, from a folder.
pub fn import_all(groups: &[Resource], folder: &str) -> String {
    let mut groups: Vec<&Resource> = groups.iter().collect();
    groups.sort_by(|one, other| one.file.cmp(&other.file));
    let one = |one: &&Resource| {
        format!("import {{ {} }} from \"{folder}/{}.js\";\n", one.class, one.file)
    };
    groups.iter().map(one).collect()
}

fn imports(helpers: &BTreeSet<&str>, places: &Places, has_methods: bool) -> String {
    let uses: BTreeSet<&str> = places.output.uses.union(&places.input.uses).copied().collect();
    let mut out = String::new();
    for module in ["inputs", "models"].into_iter().filter(|name| uses.contains(name)) {
        out.push_str(&format!("import type * as {module} from \"../{module}.js\";\n"));
    }
    out.push_str("import type { Connection } from \"../runtime/connection.js\";\n");
    out.push_str(&types_import("../runtime/pages.js", &uses, &["Page"]));
    if has_methods {
        out.push_str("import type { CallOptions } from \"../runtime/settings.js\";\n");
    }
    let types = ["Dict", "Upload"].into_iter().filter(|name| uses.contains(name));
    if helpers.is_empty() {
        out.push_str(&types_import("../runtime/values.js", &uses, &["Dict", "Upload"]));
        return out;
    }
    let mut names: Vec<(String, String)> =
        types.map(|name| (name.to_lowercase(), format!("type {name}"))).collect();
    names.extend(helpers.iter().map(|name| ((*name).to_owned(), (*name).to_owned())));
    names.sort();
    let names: Vec<String> = names.into_iter().map(|(_, name)| name).collect();
    out.push_str(&format!("import {{ {} }} from \"../runtime/values.js\";\n", names.join(", ")));
    out
}
