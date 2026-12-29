# abracadapi, for coding agents

## To use it in another project

- `crates/cli/skills/abracadapi/SKILL.md` says which command does what, and the rules. `llms.txt` has it all
  in one page.
- `abracadapi connect --to claude` (or `codex`) puts that skill in a project.

## To change it

Rust, edition 2024. One binary, published to PyPI with maturin.

| Where | What it does |
|---|---|
| `crates/spec` | Reads OpenAPI 2.0, 3.0 and 3.1 into operations, types and credentials. `swagger.rs` turns 2.0 into 3.0 |
| `crates/plan` | Decides the names: groups, methods, options and variables |
| `crates/python`, `typescript`, `go`, `rust` | Write an SDK each. `runtime/` is the part that is copied as it is |
| `crates/call` | Makes a call: arguments, credentials, OAuth, login and HTTP |
| `crates/app`, `mcp`, `skill`, `diff` | The program, the MCP server, the skill and the comparison of versions |
| `crates/cli` | The commands |

The generators share only `spec` and `plan`, and never use each other. `docs/design.md` has the reasons.

```bash
cargo test --workspace     # the binary
make python                # the Python SDK, used as anybody would. Also typescript, go and rust
make ci                    # everything, as before a release
```

`make ci` needs Rust, uv, Bun, Node and Go. A change is done when it passes.

- The document is not trusted. A text of it that reaches the code that is written is escaped, and
  `hostile.yaml` tries to break it: add your case there.
- What one SDK does, the four do. A change in one `runtime/` needs the same in the others, with its test.
- `unsafe`, `unwrap`, `expect`, `panic` and indexing are refused by the linter, except in tests. Do not
  silence it.
- A secret never reaches an error, a log or an argument, and never goes to another host.
- Files have fewer than 300 lines, and functions fewer than 50.
- `target/` has what the tests write. Do not edit it.
