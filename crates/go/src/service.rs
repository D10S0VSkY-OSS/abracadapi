//! One file of operations.

use abracadapi_plan::{Group, Named};

use crate::{
    method::Method,
    names::{Scope, exported},
    types::Types,
};

/// A group of operations as the client shows it.
pub struct Service {
    pub field: String,
    pub name: String,
    /// A call that only reads, for the README.
    pub example: Option<String>,
}

pub fn write<'a>(
    group: Group<'a>,
    field: String,
    package: &str,
    types: &mut Types<'a>,
) -> (Service, String) {
    let name = types.scope.unique(&format!("{field}Service"));
    let mut scope = Scope::default();
    let new = |named: Named<'a>| {
        Method::new(scope.unique(&exported(&named.name)), named, &group.name, types)
    };
    let methods: Vec<Method> = group.methods.into_iter().map(new).collect();
    let mut code = format!(
        "// {name} has the operations of {field}.\ntype {name} struct{{ api *connection }}\n"
    );
    for method in &methods {
        code.push_str(&method.write(&name, types));
        types.files.extend(method.is_multipart().then_some("multipart.go"));
        types.files.extend(method.is_multipart().then_some("upload.go"));
    }
    let example = methods.iter().find(|method| method.is_simple()).map(|method| {
        let params = method.params.as_ref().map(|name| format!(", {package}.{name}{{}}"));
        format!("{field}.{}(ctx{})", method.name, params.unwrap_or_default())
    });
    let first = methods.first().map(|method| format!("{field}.{}(ctx, ...)", method.name));
    let example = example.or(first);
    (Service { field, name, example }, code)
}
