//! One file of operations.

use std::collections::BTreeMap;

use abracadapi_plan::{Group, Named};

use crate::{
    method::Method,
    names::{Scope, exported},
    text::{self, Table},
    types::Types,
};

/// A group of operations as the client shows it.
pub struct Service {
    pub field: String,
    pub name: String,
    /// A call that only reads, for the README.
    pub example: Option<String>,
    has_methods: bool,
    /// Those inside it.
    groups: Vec<Service>,
}

impl Service {
    /// The lines that make it, inside `owner`.
    pub fn start(&self, owner: &str) -> String {
        let field = format!("{owner}.{}", self.field);
        let value = match (self.has_methods, self.groups.is_empty()) {
            (true, true) => "{api}",
            (true, false) => "{api: api}",
            (false, _) => "{}",
        };
        let groups: String = self.groups.iter().map(|one| one.start(&field)).collect();
        format!("\t{field} = &{}{value}\n{groups}", self.name)
    }
}

/// The type of a service.
fn head(name: &str, whole: &str, has_methods: bool, groups: &[Service]) -> String {
    let about = format!("// {name} has the operations of {whole}.\ntype {name} struct");
    if groups.is_empty() {
        return format!("{about}{{ api *connection }}\n");
    }
    let mut table = Table::default();
    for one in groups {
        table.row("", vec![one.field.clone(), format!("*{}", one.name)]);
    }
    let own = if has_methods { "\tapi *connection\n\n" } else { "" };
    format!("{about} {{\n{own}{}}}\n", table.finish())
}

/// Writes the groups, with what they have in common.
pub struct Writer<'a, 'b> {
    pub package: &'b str,
    pub types: &'b mut Types<'a>,
    /// The names of the files.
    pub names: Scope,
    pub files: BTreeMap<String, String>,
}

impl<'a> Writer<'a, '_> {
    /// The group and those inside it. `whole` is its name with those of the groups where it is.
    pub fn write(&mut self, group: Group<'a>, field: String, whole: &str) -> Service {
        let file = self.names.file(&group.name);
        let types = &mut *self.types;
        let name = types.scope.unique(&format!("{whole}Service"));
        let mut scope = Scope::default();
        let new = |named: Named<'a>| {
            Method::new(scope.unique(&exported(&named.name)), named, &group.name, types)
        };
        let methods: Vec<Method> = group.methods.into_iter().map(new).collect();
        let mut code = String::new();
        for method in &methods {
            code.push_str(&method.write(&name, types));
            types.files.extend(method.is_multipart().then_some("multipart.go"));
            types.files.extend(method.is_multipart().then_some("upload.go"));
        }
        let inside = |one: Group<'a>| {
            let whole = exported(&one.name);
            let field = scope.unique(&exported(&one.label));
            self.write(one, field, &whole)
        };
        let groups: Vec<Service> = group.groups.into_iter().map(inside).collect();
        let head = head(&name, whole, !methods.is_empty(), &groups);
        self.files.insert(format!("{file}.go"), text::file(self.package, &(head + &code)));

        let example = methods.iter().find(|method| method.is_simple()).map(|method| {
            let params =
                method.params.as_ref().map(|name| format!(", {}.{name}{{}}", self.package));
            format!("{}(ctx{})", method.name, params.unwrap_or_default())
        });
        let first = methods.first().map(|method| format!("{}(ctx, ...)", method.name));
        let example = example.or(first);
        let example = example.or_else(|| groups.iter().find_map(|one| one.example.clone()));
        let example = example.map(|call| format!("{field}.{call}"));
        Service { field, name, example, has_methods: !methods.is_empty(), groups }
    }
}
