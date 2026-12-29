//! One file of operations: a class, and the types that only its methods use.

use api2sdk_plan::{Group, Scope, camel, pascal};

use crate::{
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
}

/// The parts of `runtime/values.ts` that code calls, and how the code says it.
const HELPERS: [(&str, &str); 3] =
    [("record", ": record(["), ("segment", "${segment("), ("styled", " styled(")];

impl Resource {
    /// `scope` has the names of the groups before this one.
    pub fn new(group: Group, scope: &mut Scope, files: &mut Scope, types: &mut Types) -> Self {
        let name = pascal(&group.name);
        let mut places =
            Places { output: Place::new(Side::Output, true), input: Place::new(Side::Input, true) };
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
        let text = format!(
            "/** The operations of `{}`. */\n\n{}{declared}\nexport class {class} {{\n\
             \treadonly #client: Connection;\n\n\tconstructor(client: Connection) {{\n\
             \t\tthis.#client = client;\n\t}}\n{code}}}\n",
            group.name,
            imports(&code, &places)
        );
        let example = methods.iter().find_map(Method::example);
        Self {
            attribute: scope.unique(&camel(&group.name)),
            class,
            file: files.unique(&names::kebab(&group.name)),
            example: example.map(|(name, is_list)| (name.to_owned(), is_list)),
            text,
        }
    }
}

fn imports(code: &str, places: &Places) -> String {
    let uses: std::collections::BTreeSet<&str> =
        places.output.uses.union(&places.input.uses).copied().collect();
    let mut out = String::new();
    for module in ["inputs", "models"].into_iter().filter(|name| uses.contains(name)) {
        out.push_str(&format!("import type * as {module} from \"../{module}.js\";\n"));
    }
    out.push_str("import type { Connection } from \"../runtime/connection.js\";\n");
    out.push_str(&types_import("../runtime/pages.js", &uses, &["Page"]));
    out.push_str("import type { CallOptions } from \"../runtime/settings.js\";\n");
    // Without the comments, where a text could look like code.
    let code: String =
        code.lines().filter(|line| !line.trim_start().starts_with(['*', '/'])).collect();
    let helpers: Vec<&str> =
        HELPERS.iter().filter(|(_, mark)| code.contains(mark)).map(|(name, _)| *name).collect();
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
