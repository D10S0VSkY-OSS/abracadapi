use serde_json::{Value, json};

/// What a command did, for a person and for a program.
#[derive(Default)]
pub struct Outcome {
    /// Without the last line end.
    pub text: String,
    pub data: Value,
}

impl Outcome {
    /// Something that was written in a folder or a file.
    pub fn written(path: &std::path::Path, text: String, mut data: Value) -> Self {
        if let Some(all) = data.as_object_mut() {
            all.insert("path".to_owned(), json!(path.to_string_lossy()));
        }
        Self { text, data }
    }

    pub fn print(&self, as_json: bool) {
        match as_json {
            true if self.data.is_null() => {}
            true => println!("{:#}", self.data),
            false if self.text.is_empty() => {}
            false => println!("{}", self.text),
        }
    }
}
