mod all_of;

use serde_json::{Map, Value};

use crate::{Document, parameter::text};

/// Shapes nested deeper than this inside one definition are left loose.
const MAX_DEPTH: usize = 24;

/// A schema reduced to what a typed language can say.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Any,
    Null,
    Bool,
    Int,
    Float,
    Text,
    DateTime,
    Date,
    Bytes,
    Literal(Vec<Value>),
    List(Box<Type>),
    Map(Box<Type>),
    /// A named definition, by its key in `components/schemas`.
    Named(String),
    Object(Object),
    Union(Vec<Type>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Object {
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub required: bool,
    pub description: String,
    pub ty: Type,
}

/// `Pet` for `#/components/schemas/Pet`.
pub fn component_name(reference: &str) -> Option<String> {
    let name = reference.strip_prefix("#/components/schemas/")?;
    (!name.contains('/')).then(|| name.replace("~1", "/").replace("~0", "~"))
}

impl Type {
    pub fn read(doc: &Document, schema: &Value) -> Self {
        read(doc, schema, 0)
    }

    /// `T | None`, without repeating `None`.
    pub fn or_null(self) -> Self {
        union(vec![self, Self::Null])
    }
}

fn read(doc: &Document, schema: &Value, depth: usize) -> Type {
    let Some(map) = schema.as_object() else { return Type::Any };
    if depth > MAX_DEPTH {
        return Type::Any;
    }
    let ty = read_reference(doc, map, depth).unwrap_or_else(|| read_shape(doc, map, depth));
    match map.get("nullable").and_then(Value::as_bool) {
        Some(true) => ty.or_null(),
        _ => ty,
    }
}

fn read_reference(doc: &Document, map: &Map<String, Value>, depth: usize) -> Option<Type> {
    let reference = map.get("$ref")?.as_str()?;
    let Ok(target) = doc.lookup(reference) else { return Some(Type::Any) };
    Some(match component_name(reference) {
        Some(name) => Type::Named(name),
        None => read(doc, target, depth + 1),
    })
}

fn read_shape(doc: &Document, map: &Map<String, Value>, depth: usize) -> Type {
    if let Some(value) = map.get("const") {
        return literal(std::slice::from_ref(value));
    }
    if let Some(values) = map.get("enum").and_then(Value::as_array) {
        return literal(values);
    }
    if let Some(parts) = map.get("allOf").and_then(Value::as_array) {
        return all_of::read(doc, map, parts, depth);
    }
    let options = ["oneOf", "anyOf"].iter().find_map(|key| map.get(*key)?.as_array());
    // `required` alternatives (`anyOf: [{required: [a]}]`) are rules, not types.
    let options = options.filter(|all| !map.contains_key("properties") && all.iter().any(is_type));
    if let Some(options) = options {
        return union(options.iter().map(|option| read(doc, option, depth + 1)).collect());
    }
    match map.get("type") {
        Some(Value::Array(names)) => {
            let names = names.iter().filter_map(Value::as_str);
            union(names.map(|name| read_named(doc, name, map, depth)).collect())
        }
        Some(Value::String(name)) => read_named(doc, name, map, depth),
        _ if map.contains_key("properties") || map.contains_key("additionalProperties") => {
            read_named(doc, "object", map, depth)
        }
        _ if map.contains_key("items") => read_named(doc, "array", map, depth),
        _ => Type::Any,
    }
}

fn is_type(schema: &Value) -> bool {
    let rules = ["required", "not", "description", "title"];
    let keys = schema.as_object().map(|map| map.keys());
    keys.is_some_and(|mut keys| keys.any(|key| !rules.contains(&key.as_str())))
}

fn read_named(doc: &Document, name: &str, map: &Map<String, Value>, depth: usize) -> Type {
    let format = map.get("format").and_then(Value::as_str).unwrap_or_default();
    match (name, format) {
        ("null", _) => Type::Null,
        ("boolean", _) => Type::Bool,
        ("integer", _) => Type::Int,
        ("number", _) => Type::Float,
        ("string", "date-time") => Type::DateTime,
        ("string", "date") => Type::Date,
        ("string", "binary") => Type::Bytes,
        ("string", _) => Type::Text,
        ("array", _) => {
            let item = map.get("items").map_or(Type::Any, |item| read(doc, item, depth + 1));
            Type::List(Box::new(item))
        }
        ("object", _) => read_object(doc, map, depth),
        _ => Type::Any,
    }
}

fn read_object(doc: &Document, map: &Map<String, Value>, depth: usize) -> Type {
    let fields = own_fields(doc, map, depth);
    if !fields.is_empty() {
        return Type::Object(Object { fields });
    }
    let values = map.get("additionalProperties").filter(|value| value.is_object());
    Type::Map(Box::new(values.map_or(Type::Any, |value| read(doc, value, depth + 1))))
}

fn own_fields(doc: &Document, map: &Map<String, Value>, depth: usize) -> Vec<Field> {
    let required = map.get("required").and_then(Value::as_array);
    let is_required = |name: &str| required.is_some_and(|all| all.iter().any(|one| one == name));
    let properties = map.get("properties").and_then(Value::as_object).into_iter().flatten();
    let field = |(name, schema): (&String, &Value)| Field {
        name: name.clone(),
        required: is_required(name),
        description: text(schema, "description"),
        ty: read(doc, schema, depth + 1),
    };
    properties.map(field).collect()
}

fn literal(values: &[Value]) -> Type {
    let simple = |value: &&Value| value.is_string() || value.is_i64() || value.is_boolean();
    let mut kept: Vec<Value> = Vec::new();
    values.iter().filter(simple).for_each(|value| {
        if !kept.contains(value) {
            kept.push(value.clone());
        }
    });
    let has_null = values.iter().any(Value::is_null);
    match (kept.is_empty(), has_null) {
        (true, true) => Type::Null,
        (true, false) => Type::Any,
        (false, true) => Type::Literal(kept).or_null(),
        (false, false) => Type::Literal(kept),
    }
}

/// Flattens nested unions and drops repeats. `Any` absorbs the rest.
fn union(options: Vec<Type>) -> Type {
    let mut flat: Vec<Type> = Vec::new();
    let nested = options.into_iter().flat_map(|option| match option {
        Type::Union(inner) => inner,
        one => vec![one],
    });
    for option in nested {
        if flat.contains(&option) {
            continue;
        }
        let literals = flat.iter_mut().find_map(|one| match one {
            Type::Literal(values) => Some(values),
            _ => None,
        });
        // Two lists of values are one longer list.
        if let (Type::Literal(new), Some(old)) = (&option, literals) {
            let new: Vec<Value> =
                new.iter().filter(|value| !old.contains(value)).cloned().collect();
            old.extend(new);
            continue;
        }
        flat.push(option);
    }
    if flat.contains(&Type::Any) || flat.is_empty() {
        return Type::Any;
    }
    // `None` goes last, as people write it.
    flat.sort_by_key(|option| *option == Type::Null);
    if flat.len() == 1 { flat.remove(0) } else { Type::Union(flat) }
}
