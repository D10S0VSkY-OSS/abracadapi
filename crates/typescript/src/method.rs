//! One operation as a method.

mod call;

use abracadapi_plan::{Argument, Method as Plan, Named, Place as In, Reply, camel, pascal};
use abracadapi_spec::{BodyKind, Field, Object, Operation, Type, summary};

use crate::{
    layout::{Doc, fit, render, text},
    names,
    shape::{Shape, generic},
    text::{comment, tag},
    types::{Place, Side, Types},
};

/// Where the types of a file of operations are written.
pub struct Places {
    pub output: Place,
    pub input: Place,
    /// What `runtime/check.ts` has to find in the answer of the last method, if it does.
    pub returns: Option<String>,
}

/// A value of the call: where it goes and what the code says to read it.
struct Given {
    argument: Argument,
    code: String,
}

pub struct Method<'a> {
    pub name: String,
    operation: &'a Operation,
    plan_is_open: bool,
    /// The header that makes it safe to repeat.
    key: Option<String>,
    reply: Reply,
    path: Vec<Given>,
    params: Vec<Given>,
    /// The type with the values that are not in the path.
    params_type: Option<String>,
}

impl<'a> Method<'a> {
    pub fn new(name: String, named: Named<'a>, group: &str, types: &mut Types) -> Self {
        let mut plan = Plan::new(types.doc, named);
        let key = plan.take_key();
        let operation = plan.operation;
        let (in_path, params): (Vec<_>, Vec<_>) =
            plan.arguments.into_iter().partition(Argument::is_in_path);
        let mut scope = names::of_method();
        // Some documents declare values that their path does not have.
        let in_path =
            in_path.into_iter().filter(|one| operation.path.contains(&format!("{{{}}}", one.wire)));
        let path = in_path.map(|argument| {
            let code = scope.unique(&camel(&argument.name));
            Given { argument, code }
        });
        let path = path.collect();
        let mut scope = names::of_params();
        let params: Vec<Given> = params
            .into_iter()
            .map(|argument| Given { code: scope.unique(&camel(&argument.name)), argument })
            .collect();
        let place = Place::new(Side::Output, true);
        let params_type = (!params.is_empty())
            .then(|| types.unique(&format!("{group}{}Params", pascal(&name)), &place));
        let plan_is_open = plan.body_is_open;
        Self { name, operation, plan_is_open, key, reply: plan.reply, path, params, params_type }
    }

    /// The types that the method needs and its code.
    pub fn write(&self, group: &str, types: &mut Types, places: &mut Places) -> (String, String) {
        let hint = format!("{group}{}", pascal(&self.name));
        let mut declared = String::new();
        if let Some(name) = &self.params_type {
            let fields = self.params.iter().map(|one| self.field(one)).collect();
            declared.push('\n');
            let object = Object { fields };
            declared.push_str(&types.interface(name, &hint, &object, &mut places.input));
        }
        let signature = self.signature(&hint, types, places);
        declared.push_str(&types.extras(&mut places.input));
        declared.push_str(&types.extras(&mut places.output));
        (
            declared,
            format!(
                "{}{signature} {{\n{}\t}}\n",
                self.about(),
                self.call(places.returns.as_deref())
            ),
        )
    }

    fn field(&self, given: &Given) -> Field {
        let argument = &given.argument;
        let is_raw = argument.place == In::Body && self.body_is(BodyKind::Raw);
        Field {
            name: given.code.clone(),
            required: argument.required,
            description: argument.about.clone(),
            // What is sent as it comes is a file or a text.
            ty: if is_raw {
                Type::Union(vec![Type::Bytes, Type::Text])
            } else {
                argument.ty.clone()
            },
        }
    }

    fn body_is(&self, kind: BodyKind) -> bool {
        self.operation.body.as_ref().is_some_and(|body| body.kind == kind)
    }

    fn about(&self) -> String {
        let operation = self.operation;
        let call = format!("{} {}", operation.method, operation.path);
        let title = if operation.summary.is_empty() { &call } else { &operation.summary };
        let mut parts = vec![summary(title, 90), summary(&operation.description, 500)];
        parts.dedup();
        let about = |one: &Given| {
            let text = &one.argument.about;
            (!text.is_empty()).then(|| format!("`{}`: {text}", one.code))
        };
        parts.extend(self.path.iter().filter_map(about));
        let written = comment(&parts, 1);
        if operation.deprecated { tag("@deprecated", &written, 1) } else { written }
    }

    fn signature(&self, hint: &str, types: &mut Types, places: &mut Places) -> String {
        let mut all: Vec<Vec<Doc>> = Vec::new();
        for one in &self.path {
            let hint = format!("{hint}{}", pascal(&one.argument.name));
            let shape = types.shape(&one.argument.ty, &hint, &mut places.input);
            all.push([vec![text(format!("{}:", one.code))], shape.after_colon()].concat());
        }
        if let Some(name) = &self.params_type {
            let is_optional = self.params.iter().all(|one| !one.argument.required);
            let default = if is_optional { " = {}" } else { "" };
            all.push(vec![text(format!("params: {name}{default}"))]);
        }
        all.push(vec![text("options: CallOptions = {}")]);
        let mut inside = vec![Doc::Soft];
        for (at, one) in all.into_iter().enumerate() {
            if at > 0 {
                inside.extend([text(","), Doc::Line]);
            }
            inside.extend(one);
        }
        inside.push(Doc::IfBroken(","));
        let returns = self.returns(hint, types, places);
        let start = text(format!("async {}(", self.name));
        let params = vec![Doc::Indent(inside), Doc::Soft];
        let parts = [vec![start], params, vec![text("): ")], returns, vec![text(" {")]].concat();
        // The arguments break before what it returns, even when that would be enough.
        let parts = if fit(&parts, 1) { vec![Doc::Group(parts)] } else { parts };
        let line = render(&parts, 1);
        line.strip_suffix(" {").unwrap_or(&line).to_owned()
    }

    fn returns(&self, hint: &str, types: &mut Types, places: &mut Places) -> Vec<Doc> {
        let hint = format!("{hint}Reply");
        let mut shape = |ty: &Type| Box::new(types.shape(ty, &hint, &mut places.output));
        let shape = match &self.reply {
            Reply::Nothing => Shape::Word("void"),
            Reply::Text => Shape::Word("string"),
            Reply::Bytes => Shape::Of("Uint8Array", Box::new(Shape::Word("ArrayBuffer"))),
            Reply::Json(ty) => *shape(ty),
            Reply::Events(ty) => Shape::Of("AsyncGenerator", shape(ty)),
            Reply::Linked(item) | Reply::Cursor { item, .. } => {
                let shape = Shape::Of("Page", shape(item));
                places.output.uses.insert("Page");
                shape
            }
        };
        let is_list = matches!(self.reply, Reply::Linked(_) | Reply::Cursor { .. });
        let checked = match (&self.reply, &shape) {
            (Reply::Json(_), shape) => Some(shape.plain()),
            (Reply::Events(_), Shape::Of(_, item)) => Some(item.plain()),
            (_, Shape::Of(_, item)) if is_list => Some(Shape::List(item.clone()).plain()),
            _ => None,
        };
        places.returns = checked.filter(|_| types.checks.is_some());
        generic("Promise", &shape)
    }

    /// The call as somebody would write it, when it needs no values and changes nothing.
    pub fn example(&self) -> Option<(&str, bool)> {
        let is_free = self.path.is_empty() && self.params.iter().all(|one| !one.argument.required);
        let is_list = matches!(self.reply, Reply::Linked(_) | Reply::Cursor { .. });
        (is_free && self.operation.is_read_only()).then_some((self.name.as_str(), is_list))
    }
}
