//! Structs.

use std::collections::HashSet;

use abracadapi_spec::{Object, summary};

use super::{Place, Side, Types};
use crate::{
    names::{Scope, exported},
    text::{Table, comment, string},
};

const EXTRA: &str = "Extra has the fields that the document does not mention.";

/// A field whose name does not fit in a tag: its name in the request and in Go.
pub struct Odd {
    pub wire: String,
    pub name: String,
}

/// Whether `encoding/json` reads the name from a tag.
pub fn fits_in_tag(name: &str) -> bool {
    let is_good = |c: char| "!#$%&()*+-./:;<=>?@[]^_{|}~ ".contains(c) || is_known_letter(c);
    // A single `-` would mean that the field has no JSON.
    !name.is_empty() && name != "-" && name.chars().all(is_good)
}

/// The letters where Go and Rust agree without a doubt.
fn is_known_letter(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || (c.is_alphabetic()
            && matches!(c, 'À'..='ʯ' | 'Α'..='ԯ' | 'ぁ'..='ヺ' | '一'..='鿋' | '가'..='힣'))
}

/// The tag of a field, which is left out when its type says that it is empty.
pub fn tag(name: &str, omit: &str) -> String {
    format!("`json:\"{name}{omit}\"`")
}

impl Types<'_> {
    pub(super) fn object(
        &mut self,
        name: &str,
        object: &Object,
        about: &str,
        place: &Place,
    ) -> String {
        let is_output = place.side == Side::Output;
        let mut scope = Scope::new(&["Extra", "MarshalJSON", "UnmarshalJSON"]);
        let mut table = Table::default();
        let mut odd = Vec::new();
        for field in &object.fields {
            let is_odd = !fits_in_tag(&field.name);
            if is_odd && is_output {
                // It stays in `Extra`.
                continue;
            }
            let ending = exported(&field.name);
            let in_go = scope.unique(&ending);
            let mut ty = self.write(&field.ty, &place.inside(&ending));
            if let (Some(owner), true) = (&place.owner, field.required) {
                ty.is_null |= self.holds(&field.ty, owner, &mut HashSet::new());
            }
            let text = if is_output {
                ty.pointer_if(ty.is_null || !field.required)
            } else {
                ty.given(field.required)
            };
            let omit = match (field.required, is_output) {
                (true, _) => "",
                (false, true) => ",omitempty",
                (false, false) => ",omitzero",
            };
            let tag = if is_odd { "`json:\"-\"`".to_owned() } else { tag(&field.name, omit) };
            table.row(&summary(&field.description, 200), vec![in_go.clone(), text, tag]);
            if is_odd {
                odd.push(Odd { wire: field.name.clone(), name: in_go });
            }
        }
        if is_output {
            self.files.extend(["decode.go", "fields.go"]);
            let extra = ["Extra", "map[string]json.RawMessage", "`json:\"-\"`"];
            table.row(EXTRA, extra.map(str::to_owned).to_vec());
        }
        let about = comment(&[about.to_owned()], "");
        let body = format!("{about}type {name} struct {{\n{}}}\n", table.finish());
        if is_output {
            return format!(
                "{body}\n// UnmarshalJSON reads the object and keeps the fields that are not mentioned.\n\
                 func (v *{name}) UnmarshalJSON(data []byte) error {{\n\ttype bare {name}\n\t\
                 return decode(data, (*bare)(v), &v.Extra)\n}}\n"
            );
        }
        body + &self.odd_fields(name, &odd)
    }

    /// Writes the fields that a tag cannot name.
    pub fn odd_fields(&mut self, name: &str, odd: &[Odd]) -> String {
        if odd.is_empty() {
            return String::new();
        }
        self.files.insert("names.go");
        let one = |odd: &Odd| format!("\t\tnamed{{{}, v.{}}},\n", string(&odd.wire), odd.name);
        format!(
            "\n// MarshalJSON adds the fields whose names a tag cannot hold.\n\
             func (v {name}) MarshalJSON() ([]byte, error) {{\n\ttype bare {name}\n\t\
             return addFields(\n\t\tbare(v),\n{}\t)\n}}\n",
            odd.iter().map(one).collect::<String>()
        )
    }
}
