//! The document inside the program, after the last byte that the system runs.

use std::{
    env, fs,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use abracadapi_spec::{Api, Document};
use anyhow::{Context, Result};
use serde_json::{Value, json};

/// The last bytes of a program with a document, after the length of the document.
const MARK: &[u8; 16] = b"abracadapi-embed";
const TAIL: i64 = 24;

pub struct Embedded {
    /// The name of the program, which starts its variables: `shop` gives `SHOP_TOKEN`.
    pub name: String,
    pub base_url: Option<String>,
    pub allow_write: bool,
    pub only: Vec<String>,
    /// The words that write it again.
    pub recipe: Vec<String>,
    pub document: Value,
}

impl Embedded {
    /// The document of this program. `abracadapi` itself has none.
    pub fn of_this_program() -> Result<Option<Self>> {
        // Without a way to read its own file, it can only be the plain one.
        env::current_exe().map_or(Ok(None), |program| Self::of(&program))
    }

    /// The document of a program that `write` made.
    pub fn of(program: &Path) -> Result<Option<Self>> {
        let Ok(mut file) = fs::File::open(program) else { return Ok(None) };
        let Some(length) = length(&mut file) else { return Ok(None) };
        file.seek(SeekFrom::End(-TAIL - length))?;
        let mut bytes = vec![0; usize::try_from(length)?];
        file.read_exact(&mut bytes)?;
        let mut all: Value = serde_json::from_slice(&bytes).context("this program is damaged")?;
        let text = |name: &str| all.get(name).and_then(Value::as_str).map(str::to_owned);
        let words = |name: &str| {
            let all = all.get(name).and_then(Value::as_array).into_iter().flatten();
            all.filter_map(Value::as_str).map(str::to_owned).collect()
        };
        Ok(Some(Self {
            name: text("name").unwrap_or_default(),
            base_url: text("base_url"),
            allow_write: all.get("allow_write") == Some(&Value::Bool(true)),
            only: words("only"),
            recipe: words("recipe"),
            document: all.get_mut("document").map(Value::take).unwrap_or_default(),
        }))
    }

    /// Takes the document out: the operations on offer, and how many were left out because they write.
    pub fn api(&mut self) -> Result<(Api, usize)> {
        let mut api = Api::new(Document::from_value(self.document.take())?)?;
        let hidden = api.narrow(&self.only, self.allow_write)?;
        api.base_url = self.base_url.clone().or(api.base_url);
        Ok((api, hidden))
    }
}

/// The length of the document at the end of a program that has one.
fn length(file: &mut fs::File) -> Option<i64> {
    let mut tail = [0; TAIL as usize];
    file.seek(SeekFrom::End(-TAIL)).ok()?;
    file.read_exact(&mut tail).ok()?;
    let (length, _) = tail.split_first_chunk::<8>().filter(|(_, mark)| mark == MARK)?;
    Some(i64::from_le_bytes(*length))
}

/// Whether a file is a program that `write` made, and so may be replaced.
pub fn is_ours(path: &Path) -> bool {
    fs::File::open(path).is_ok_and(|mut file| length(&mut file).is_some())
}

/// Copies this program to `out` with the document at its end.
pub fn write(out: &Path, embedded: &Embedded) -> Result<()> {
    let Embedded { name, base_url, allow_write, only, recipe, document } = embedded;
    let bytes = serde_json::to_vec(&json!({
        "name": name, "base_url": base_url, "allow_write": allow_write, "only": only,
        "recipe": recipe,
        "document": document,
    }))?;
    let mut program = fs::read(env::current_exe()?)?;
    program.extend_from_slice(&bytes);
    program.extend_from_slice(&i64::try_from(bytes.len())?.to_le_bytes());
    program.extend_from_slice(MARK);
    // Written apart and moved, so that a program in use is never half replaced.
    let folder = out.parent().filter(|folder| !folder.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    fs::create_dir_all(folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let mut file = tempfile::NamedTempFile::new_in(folder)
        .with_context(|| format!("cannot write {}", out.display()))?;
    file.write_all(&program)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file().set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    file.persist(out).with_context(|| format!("cannot write {}", out.display()))?;
    Ok(())
}
