//! One file of operations: a struct whose functions are the calls.

use abracadapi_plan::{Group, Named, Scope};

use crate::{
    layout,
    method::Method,
    names::{self, Classes},
    types::{Types, imports},
};

/// A group of operations as the client shows it.
pub struct Resource {
    /// The function of who has it.
    pub name: String,
    pub class: String,
    /// A call that only reads and needs no value, for the README.
    pub example: Option<String>,
}

impl Resource {
    /// The function that gives it. `place` is where its type is.
    pub fn function(&self, place: &str, lifetime: &str, http: &str) -> String {
        let Self { name, class, .. } = self;
        let head = layout::signature(
            4,
            &format!("pub fn {name}"),
            &["&self".to_owned()],
            &format!(" -> {place}::{class}<{lifetime}> {{"),
        );
        let body = layout::literal(8, &format!("{place}::{class}"), &[format!("http: {http}")]);
        format!("{head}{body}    }}\n")
    }
}

/// Writes the groups, with what they have in common.
pub struct Writer<'a, 'b> {
    pub types: &'b mut Types<'a>,
    /// The names of the files and of the types.
    pub files: Scope,
    pub classes: Classes,
    /// Each file, with its type and its text.
    pub written: Vec<(String, String, String)>,
}

impl<'a> Writer<'a, '_> {
    /// The group and those inside it.
    pub fn write(&mut self, name: String, group: Group<'a>) -> Resource {
        let class = self.classes.unique(&names::class(&group.name));
        let file = self.files.unique(&group.name);
        let mut scope = names::of_group();
        let new =
            |named: Named<'a>| Method::new(scope.unique(&named.name), named, &class, self.types);
        let methods: Vec<Method> = group.methods.into_iter().map(new).collect();
        let mut uses = std::mem::take(&mut self.types.outside);
        uses.insert("Http");
        let inside = |one: Group<'a>| self.write(scope.unique(&one.label), one);
        let groups: Vec<Resource> = group.groups.into_iter().map(inside).collect();

        let mut functions: Vec<String> = Vec::new();
        if !groups.is_empty() {
            // What they give lives as long as the client, and not as this group.
            let all = groups.iter().map(|one| one.function("super", "'a", "self.http"));
            let all = all.collect::<Vec<_>>().join("\n");
            functions.push(format!("impl<'a> {class}<'a> {{\n{all}}}\n"));
        }
        if !methods.is_empty() {
            let all: Vec<&str> = methods.iter().map(|method| method.text.as_str()).collect();
            functions.push(format!("impl {class}<'_> {{\n{}}}\n", all.join("\n")));
        }
        let text = format!(
            "//! The operations of `{file}`.\n\n{}\n/// The operations of `{file}`.\n\
             #[derive(Clone, Copy, Debug)]\npub struct {class}<'a> {{\n    \
             pub(crate) http: &'a Http,\n}}\n\n{}",
            imports(&uses),
            functions.join("\n"),
        );
        self.written.push((file, class.clone(), text));

        let mut examples = methods.iter().filter(|method| method.operation.is_read_only());
        let example =
            examples.find_map(|method| Some(format!("{}({})", method.name, method.example?)));
        let example = example.or_else(|| groups.iter().find_map(|one| one.example.clone()));
        let example = example.map(|call| format!("{name}().{call}"));
        Resource { name, class, example }
    }
}
