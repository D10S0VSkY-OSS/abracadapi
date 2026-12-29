use reqwest::multipart::{self, Part};
use serde::Serialize;

use super::{
    Result,
    values::{self, Pairs},
};

/// A file to upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
    /// Such as `image/png`. Some servers look at it.
    pub content_type: Option<String>,
}

/// A body with fields and files.
#[derive(Clone, Debug, Default)]
pub struct Form {
    fields: Pairs,
    files: Vec<(String, File)>,
}

impl File {
    pub fn new(name: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            name: name.into(),
            bytes: bytes.into(),
            content_type: None,
        }
    }
}

impl Form {
    /// The fields of an object.
    pub fn of(fields: &impl Serialize) -> Result<Self> {
        Ok(Self {
            fields: values::fields(fields)?,
            files: Vec::new(),
        })
    }

    pub fn text(&mut self, name: &str, value: impl Into<String>) {
        self.fields.push((name.to_owned(), value.into()));
    }

    pub fn files<'a>(&mut self, name: &str, files: impl IntoIterator<Item = &'a File>) {
        let files = files.into_iter().cloned();
        self.files.extend(files.map(|file| (name.to_owned(), file)));
    }

    pub(super) fn write(&self) -> reqwest::Result<multipart::Form> {
        let mut form = multipart::Form::new();
        for (name, value) in &self.fields {
            form = form.text(name.clone(), value.clone());
        }
        for (name, file) in &self.files {
            let mut part = Part::bytes(file.bytes.clone()).file_name(file.name.clone());
            if let Some(kind) = &file.content_type {
                part = part.mime_str(kind)?;
            }
            form = form.part(name.clone(), part);
        }
        Ok(form)
    }
}
