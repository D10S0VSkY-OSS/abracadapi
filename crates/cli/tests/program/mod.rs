use std::{path::PathBuf, process::Command};

/// Writes the program of a document.
pub fn write(document: &str, folder: &tempfile::TempDir, name: &str, options: &[&str]) -> PathBuf {
    let out = folder.path().join(name);
    let mut command = Command::new(env!("CARGO_BIN_EXE_abracadapi"));
    command.args(["cli", document, "--out"]).arg(&out).args(options);
    let output = command.output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    if cfg!(windows) { out.with_extension("exe") } else { out }
}

/// Whether it ended well, its output and its errors.
pub fn run(
    program: &PathBuf,
    words: &[&str],
    variables: &[(&str, &str)],
) -> (bool, String, String) {
    let output =
        Command::new(program).args(words).envs(variables.iter().copied()).output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (output.status.success(), text(output.stdout), text(output.stderr))
}
