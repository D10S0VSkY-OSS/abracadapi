//! What a function takes: its arguments, and a struct with the rest.

use abracadapi_plan::{Argument, Method as Plan, Place};
use abracadapi_spec::{BodyKind, Location};

use crate::{
    names,
    types::{Field, Hint, Side, Spot, Types, Uploads, Written},
};

/// The most arguments of a function, with `self` and the struct.
const MANY: usize = 7;

pub struct Input {
    /// In Rust.
    pub name: String,
    /// In the request.
    pub wire: String,
    /// How the function reads it: `id` or `params.id`.
    pub value: String,
    pub about: String,
    pub required: bool,
    pub place: Place,
    pub uploads: Uploads,
}

pub struct Inputs {
    /// Arguments of the function.
    pub own: Vec<Input>,
    /// Fields of its struct.
    pub fields: Vec<Input>,
    /// The arguments with their types.
    pub signature: Vec<String>,
    /// Whether no field of the struct is required.
    is_optional: bool,
}

impl Input {
    fn new(argument: &Argument, name: &str, value: String, uploads: Uploads) -> Self {
        Self {
            name: name.to_owned(),
            wire: argument.wire.clone(),
            value,
            about: argument.about.clone(),
            required: argument.required,
            place: argument.place,
            uploads,
        }
    }

    pub fn is_in_path(&self) -> bool {
        matches!(self.place, Place::In(Location::Path, _))
    }
}

impl Inputs {
    /// Writes the struct too. `class` is its name, if it is free, and `of`
    /// the function, for its description.
    pub fn new(plan: &Plan, class: &str, of: &str, types: &mut Types) -> Self {
        // One that the path does not mention goes nowhere.
        let is_used = |one: &&Argument| {
            !one.is_in_path() || plan.operation.path.contains(&format!("{{{}}}", one.wire))
        };
        let arguments: Vec<&Argument> = plan.arguments.iter().filter(is_used).collect();
        let is_own = |one: &Argument| {
            let is_whole_body = one.place == Place::Body && !plan.body_is_open;
            one.is_in_path() || (is_whole_body && one.required)
        };
        let own = arguments.iter().filter(|one| is_own(one)).count();
        let has_others = own < arguments.len();
        let is_short = 1 + own + usize::from(has_others) <= MANY;
        let (own, others): (Vec<_>, Vec<_>) =
            arguments.into_iter().partition(|one| is_short && is_own(one));
        let mut scope = names::of_method();
        let own = own.into_iter().map(|argument| {
            let (ty, uploads) = write_type(argument, plan, class, None, types);
            let name = scope.unique(&argument.name);
            let ty = argument_type(ty);
            (Input::new(argument, &name, name.clone(), uploads), format!("{name}: {ty}"))
        });
        let (own, mut signature): (Vec<_>, Vec<_>) = own.unzip();
        signature.insert(0, "&self".to_owned());
        if others.is_empty() {
            return Self { own, fields: Vec::new(), signature, is_optional: true };
        }
        let class = types.name(Side::Params, class);
        signature.push(format!("params: params::{class}"));
        types.mention(None, "params");
        let link = format!("crate::resources::{of}");
        types.add(Side::Params, &format!("\n/// What [`{of}`]({link}) takes.\n"));
        let is_optional = others.iter().all(|one| !one.required);
        let fields = write_struct(&others, plan, &class, types);
        Self { own, fields, signature, is_optional }
    }

    pub fn all(&self) -> impl Iterator<Item = &Input> {
        self.own.iter().chain(&self.fields)
    }

    /// The arguments of a call in an example, if it needs no value.
    pub fn example(&self) -> Option<&'static str> {
        let is_free = self.own.is_empty() && self.is_optional;
        is_free.then_some(if self.fields.is_empty() { "" } else { "Default::default()" })
    }
}

/// Adds the struct with these arguments, which are read from `params`.
fn write_struct(all: &[&Argument], plan: &Plan, class: &str, types: &mut Types) -> Vec<Input> {
    let mut scope = names::of_struct();
    let (mut inputs, mut fields) = (Vec::new(), Vec::new());
    for argument in all {
        let (ty, uploads) = write_type(argument, plan, class, Some(Side::Params), types);
        let name = scope.unique(&argument.name);
        inputs.push(Input::new(argument, &name, format!("params.{name}"), uploads));
        fields.push(Field {
            name,
            wire: argument.wire.clone(),
            ty: ty.text,
            nullable: ty.nullable,
            required: argument.required,
            about: types.about(&argument.about, &argument.ty),
            constant: types.constant(&argument.ty),
            is_inside: argument.place == Place::Body && uploads == Uploads::None,
        });
    }
    types.add_struct(class, &fields, plan.body_is_open);
    inputs
}

/// A text can be lent, and a body made from whatever has bytes.
fn argument_type(ty: Written) -> String {
    match (ty.text.as_str(), ty.nullable) {
        ("String", false) => "&str".to_owned(),
        ("Vec<u8>", _) => "impl Into<Vec<u8>>".to_owned(),
        _ => ty.whole(),
    }
}

fn write_type(
    argument: &Argument,
    plan: &Plan,
    class: &str,
    file: Option<Side>,
    types: &mut Types,
) -> (Written, Uploads) {
    let kind = plan.operation.body.as_ref().map(|body| body.kind);
    let is_whole = argument.place == Place::Body && !plan.body_is_open;
    let mut uploads = Uploads::None;
    if argument.place == Place::Body && kind == Some(BodyKind::Multipart) {
        uploads = types.uploads(&argument.ty);
    }
    let text = match (is_whole, kind, uploads) {
        (true, Some(BodyKind::Raw), _) => "Vec<u8>",
        (true, Some(BodyKind::Multipart), Uploads::None) => "Form",
        (_, _, Uploads::One) => "File",
        (_, _, Uploads::Many) => "Vec<File>",
        _ => {
            let hint = Hint { parent: class, field: &names::class(&argument.name) };
            let spot = Spot { file, side: Side::Params, owner: None, by_value: true };
            let mut written = types.write(&argument.ty, hint, spot);
            // Only a body has a way to say `null`.
            written.nullable &= argument.place == Place::Body;
            return (written, uploads);
        }
    };
    if text != "Vec<u8>" {
        types.mention(file, if text == "Form" { "Form" } else { "File" });
    }
    (Written { text: text.to_owned(), nullable: false }, uploads)
}
