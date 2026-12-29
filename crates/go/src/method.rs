//! One method of a service.

use abracadapi_plan::{Argument, Method as Plan, Named, Place, Reply};
use abracadapi_spec::{Body, BodyKind, Location, Style, Type, summary};

use crate::{
    names::{Scope, exported},
    text::{Table, comment, string},
    types::{Odd, Side, Types, fits_in_tag, tag},
};

pub struct Method<'a> {
    pub name: String,
    plan: Plan<'a>,
    /// The type that has the values outside the path, if there are any.
    pub params: Option<String>,
    /// The arguments of the path, by their place in the plan.
    in_path: Vec<(String, Argument)>,
    /// The rest, with the name of their field.
    fields: Vec<(String, Argument)>,
    hint: String,
    /// The header that makes it safe to repeat.
    key: Option<String>,
}

impl<'a> Method<'a> {
    pub fn new(name: String, named: Named<'a>, group: &str, types: &mut Types) -> Self {
        let mut plan = Plan::new(types.doc(), named);
        let key = plan.take_key();
        let hint = format!("{}{name}", exported(group));
        let arguments = std::mem::take(&mut plan.arguments);
        let (in_path, others): (Vec<_>, Vec<_>) =
            arguments.into_iter().partition(Argument::is_in_path);
        let (mut names, mut fields) = (Scope::default(), Scope::new(&["MarshalJSON"]));
        // The name of the request says more: the plan has lost the letters without case.
        let in_path = in_path.into_iter().map(|one| (names.argument(&one.wire), one)).collect();
        let field = |one: Argument| {
            let text = if one.wire.is_empty() { &one.name } else { &one.wire };
            (fields.unique(&exported(text)), one)
        };
        let fields: Vec<_> = others.into_iter().map(field).collect();
        let params = (!fields.is_empty()).then(|| types.scope.unique(&format!("{hint}Params")));
        Self { name, plan, params, in_path, fields, hint, key }
    }

    /// Whether it can be called without values of the caller.
    pub fn is_simple(&self) -> bool {
        self.plan.operation.is_read_only()
            && self.in_path.is_empty()
            && !self.fields.iter().any(|(_, one)| one.required)
    }

    pub fn write(&self, service: &str, types: &mut Types) -> String {
        let params = self.write_params(service, types);
        let (returns, end) = self.reply(types);
        let operation = self.plan.operation;
        let mut about = vec![summary(&operation.summary, 90), summary(&operation.description, 500)];
        about.dedup();
        about.retain(|part| !part.is_empty());
        let request = summary(&format!("{} {}", operation.method, operation.path), 200);
        about.push(match about.is_empty() {
            true => format!("{} sends {request}", self.name),
            false => request,
        });
        about.extend(operation.deprecated.then(|| "Deprecated: the API says so.".to_owned()));
        format!(
            "{params}\n{}{} {returns} {{\n{}{end}}}\n",
            comment(&about, ""),
            self.signature(service, types),
            self.call()
        )
    }

    fn signature(&self, service: &str, types: &mut Types) -> String {
        let mut all = vec!["ctx context.Context".to_owned()];
        for (name, one) in &self.in_path {
            let hint = format!("{}{}", self.hint, exported(&one.wire));
            all.push(format!("{name} {}", types.outside(&one.ty, &hint, Side::Input).plain()));
        }
        all.extend(self.params.as_ref().map(|name| format!("params {name}")));
        let start = format!("func (s *{service}) {}", self.name);
        let line = format!("{start}({})", all.join(", "));
        if line.len() <= 80 { line } else { format!("{start}(\n\t{},\n)", all.join(",\n\t")) }
    }

    /// The struct with the values that do not go in the path.
    fn write_params(&self, service: &str, types: &mut Types) -> String {
        let Some(params) = &self.params else { return String::new() };
        let kind = self.plan.operation.body.as_ref().map(|body| body.kind);
        // Only these bodies are written from the tags.
        let has_tags =
            self.plan.body_is_open && matches!(kind, Some(BodyKind::Json | BodyKind::Form));
        let (mut table, mut odd) = (Table::default(), Vec::new());
        for (name, one) in &self.fields {
            let mut row = vec![name.clone(), self.type_of(name, one, types)];
            let is_field = one.place == Place::Body && has_tags;
            let is_odd = is_field && !fits_in_tag(&one.wire);
            if is_odd {
                odd.push(Odd { wire: one.wire.clone(), name: name.clone() });
            }
            let omit = if one.required { "" } else { ",omitzero" };
            row.extend(has_tags.then(|| match is_field && !is_odd {
                true => tag(&one.wire, omit),
                false => "`json:\"-\"`".to_owned(),
            }));
            table.row(&one.about, row);
        }
        format!(
            "\n// {params} has the values of [{service}.{}].\ntype {params} struct {{\n{}}}\n{}",
            self.name,
            table.finish(),
            types.odd_fields(params, &odd)
        )
    }

    fn type_of(&self, name: &str, one: &Argument, types: &mut Types) -> String {
        let body = self.plan.operation.body.as_ref().filter(|_| one.place == Place::Body);
        if body.is_some_and(|body| body.kind == BodyKind::Raw) {
            return "io.Reader".to_owned();
        }
        types.outside(&one.ty, &format!("{}{name}", self.hint), Side::Input).given(one.required)
    }

    /// What it returns, and the lines that send the request.
    fn reply(&self, types: &mut Types) -> (String, String) {
        let mut write =
            |ty: &Type, end: &str| types.outside(ty, &format!("{}{end}", self.hint), Side::Output);
        let (returns, send, file) = match &self.plan.reply {
            Reply::Nothing => ("error".to_owned(), "call.Nothing(ctx)".to_owned(), ""),
            Reply::Text => ("(string, error)".to_owned(), "call.Text(ctx)".to_owned(), ""),
            Reply::Bytes => ("([]byte, error)".to_owned(), "call.Bytes(ctx)".to_owned(), ""),
            Reply::Json(ty) => {
                let ty = write(ty, "Reply").reply();
                let end = format!(
                    "\tvar reply {ty}\n\terr := call.Into(ctx, &reply)\n\treturn reply, err\n"
                );
                return (format!("({ty}, error)"), end);
            }
            Reply::Events(ty) => {
                let ty = write(ty, "Event").reply();
                (format!("iter.Seq2[{ty}, error]"), format!("events[{ty}](ctx, call)"), "events.go")
            }
            Reply::Linked(item) => {
                let ty = write(item, "Item").plain();
                (format!("(*Page[{ty}], error)"), format!("linked[{ty}](ctx, call)"), "links.go")
            }
            Reply::Cursor { item, parameter, .. } => {
                let ty = write(item, "Item").plain();
                let send = format!("cursor[{ty}](ctx, call, {})", string(parameter));
                (format!("(*Page[{ty}], error)"), send, "cursor.go")
            }
        };
        types.files.extend(Some(file).filter(|file| !file.is_empty()));
        types.files.extend(matches!(file, "links.go" | "cursor.go").then_some("pages.go"));
        (returns, format!("\treturn {send}\n"))
    }

    fn call(&self) -> String {
        let operation = self.plan.operation;
        let markers: Vec<&str> = self.in_path.iter().map(|(_, one)| one.wire.as_str()).collect();
        let path = string(&fixed(&operation.path, &markers));
        let mut out = format!("\tcall := s.api.request({}, {path})\n", string(&operation.method));
        for (name, one) in &self.in_path {
            out.push_str(&format!("\tcall.Path({}, {name})\n", string(&one.wire)));
        }
        for (name, one) in &self.fields {
            let Place::In(location, style) = one.place else { continue };
            let place = match location {
                Location::Header => "Header",
                Location::Cookie => "Cookie",
                _ => "Query",
            };
            let wire = string(&one.wire);
            out.push_str(&format!("\tcall.{place}({wire}, params.{name}, {})\n", of_style(style)));
        }
        if let Some(name) = &self.key {
            out.push_str(&format!("\tcall.key = {}\n", string(name)));
        }
        operation.body.as_ref().map(|body| self.body(body)).into_iter().for_each(|l| out += &l);
        out
    }

    fn body(&self, body: &Body) -> String {
        let mut fields = self.fields.iter().filter(|(_, one)| one.place == Place::Body);
        let kind = string(&body.content_type);
        if self.plan.body_is_open && body.kind == BodyKind::Multipart {
            let one = |(name, one): &(String, Argument)| {
                format!("\t\tpart{{{}, params.{name}}},\n", string(&one.wire))
            };
            return format!("\tcall.Multipart(\n{}\t)\n", fields.map(one).collect::<String>());
        }
        let value = match self.plan.body_is_open {
            true => "params".to_owned(),
            false => fields.next().map(|(name, _)| format!("params.{name}")).unwrap_or_default(),
        };
        let line = match body.kind {
            BodyKind::Json => format!("\tcall.JSON({kind}, {value})\n"),
            BodyKind::Form => format!("\tcall.Form({kind}, {value})\n"),
            BodyKind::Raw => format!("\tcall.Raw({kind}, {value})\n"),
            BodyKind::Multipart => format!("\tcall.MultipartBody({value})\n"),
        };
        let is_optional = self.plan.body_is_open && !body.required;
        line + if is_optional { "\tcall.OmitEmptyBody()\n" } else { "" }
    }

    pub fn is_multipart(&self) -> bool {
        let body = self.plan.operation.body.as_ref();
        body.is_some_and(|body| body.kind == BodyKind::Multipart)
    }
}

/// The path of the document as a URL has it, with the marks of its values as they are.
fn fixed(path: &str, markers: &[&str]) -> String {
    let marks: Vec<String> = markers.iter().map(|name| format!("{{{name}}}")).collect();
    let mut out = String::new();
    let mut rest = path;
    while let Some(c) = rest.chars().next() {
        if let Some(mark) = marks.iter().find(|mark| rest.starts_with(mark.as_str())) {
            out.push_str(mark);
            rest = rest.get(mark.len()..).unwrap_or_default();
            continue;
        }
        let (one, after) = rest.split_at(c.len_utf8());
        let is_code = |c: Option<char>| c.is_some_and(|c| c.is_ascii_hexdigit());
        let is_escape = c == '%' && is_code(after.chars().next()) && is_code(after.chars().nth(1));
        if c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=:@/?#[]".contains(c) || is_escape {
            out.push(c);
        } else {
            one.bytes().for_each(|byte| out.push_str(&format!("%{byte:02X}")));
        }
        rest = after;
    }
    out
}

fn of_style(style: Style) -> &'static str {
    match style {
        Style::Repeat => "repeat",
        Style::Comma => "comma",
        Style::Space => "space",
        Style::Pipe => "pipe",
        Style::Deep => "deep",
        Style::Json => "asJSON",
    }
}
