//! One file of operations: a struct whose functions are the calls.

use api2sdk_plan::Named;

use crate::{
    method::{Method, Owner},
    names,
    types::{Types, imports},
};

/// A group of operations as the client shows it.
pub struct Resource {
    /// The function of the client, and the file.
    pub name: String,
    pub class: String,
    /// A call that only reads and needs no value, for the README.
    pub example: Option<String>,
}

pub fn write<'a>(
    name: String,
    class: String,
    operations: Vec<Named<'a>>,
    types: &mut Types<'a>,
) -> (Resource, String) {
    let mut scope = names::of_group();
    let owner = Owner { class: &class, module: &name };
    let new = |named: Named<'a>| Method::new(scope.unique(&named.name), named, &owner, types);
    let methods: Vec<Method> = operations.into_iter().map(new).collect();
    let mut uses = std::mem::take(&mut types.outside);
    uses.insert("Http");
    let functions: Vec<&str> = methods.iter().map(|method| method.text.as_str()).collect();
    let text = format!(
        "//! The operations of `{name}`.\n\n{}\n/// The operations of `{name}`.\n\
         #[derive(Clone, Copy, Debug)]\npub struct {class}<'a> {{\n    pub(crate) http: &'a Http,\n}}\n\n\
         impl {class}<'_> {{\n{}}}\n",
        imports(&uses),
        functions.join("\n"),
    );
    let mut examples = methods.iter().filter(|method| method.operation.is_read_only());
    let example = examples.find_map(|method| Some(format!("{}({})", method.name, method.example?)));
    (Resource { name, class, example }, text)
}
