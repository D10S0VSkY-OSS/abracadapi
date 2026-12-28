# api2sdk: design

One Rust binary that turns an OpenAPI file into a Python SDK or a running MCP server.
Status: accepted.

```bash
uvx api2sdk build openapi.json --out my_api
uvx api2sdk mcp openapi.json
```

## Why

- Hosted SDK generators are closing or changing hands, and their output is tied to an account.
- FastMCP serves small APIs well. With Stripe's specification (612 operations) it takes 32 s to
  start, 11–14 s per search, and the full tool list weighs 404 MB.
- `openapi-python-client` stops with an error on both the Stripe and GitHub specifications.
- Cloudflare's Forge 0.5.1, also in Rust, answers in about 0.13 s but refuses both specifications,
  has no Python output, and writes MCP tool definitions rather than a running server.

## Goals, measured on the Stripe and GitHub specifications

| Goal | Target |
|---|---|
| Generate the Python SDK | under 1 s |
| Start the MCP server | under 0.2 s |
| Search operations | under 50 ms |
| "create a customer" on Stripe | the right operation comes first |
| Generated SDK | passes `ruff check` and `ty` with no findings |

## Not in the first version

TypeScript (second version), other languages, MCP over HTTP, a hosted service, OpenAPI 2.0,
importing the generator as a Python module, OAuth login flows. No telemetry, ever.

## Approaches

1. **One Rust binary published with maturin (`bindings = "bin"`), like uv and ruff.** Chosen: no
   Python needed to run it, one wheel per platform instead of one per Python version.
2. A Python extension module (PyO3). Importable, but needs Python and more wheels.
3. FastMCP for MCP and Rust only for the SDK. Less code, but slow with large APIs and two
   implementations of the same reading rules. Rejected by the project owner: everything in Rust.

4. A Python plugin for Forge. Its reader rejects the two specifications this project has to
   support, and the plugin would follow a project that is still changing quickly.

## Parts

```
crates/
  spec/   reads OpenAPI 3.0 and 3.1 (JSON, YAML) into operations and types
  sdk/    writes Python from those operations and types
  mcp/    serves them
  skill/  writes a skill that teaches an agent to call the API with curl
  cli/    the binary: `build`, `mcp` and `skill`
```

`sdk`, `mcp` and `skill` depend on `spec` and never on each other.

**spec.** Every definition is read once and referenced by name. Nothing is expanded or copied per
operation: that copying is what makes large specifications slow. Recursive types are normal input.
An unsupported construct becomes a warning and a loose type (`Any`), never a silent omission.

**sdk.** Plain, readable Python on httpx and Pydantic, with no dependency on this project:

```python
client = Github(token="...")
issue = client.issues.create(owner="o", repo="r", title="Bug")
for issue in client.issues.list_for_repo(owner="o", repo="r"):   # follows the pages
    ...
```

- Sync and async clients, typed errors, timeouts, uploads and server-sent events.
- Retries only where repeating is safe: GET, HEAD, PUT, DELETE, or a call refused with a 429.
- Groups come from tags, or from the path when there are none; methods from `operationId`.
- Pages follow the `Link` header. So does cursor pagination in the style of Stripe. A file to
  declare others and to rename methods is left for later.
- `--out` must be empty or a folder this tool generated before; anything else is refused.

**mcp.** Over stdio, with the official Rust SDK (`rmcp`).

- Up to 50 operations: one tool each. Above that, three tools: `search`, `describe`, `call`.
  `--tools all|search` forces either.
- Read-only by default: only GET and HEAD exist for the agent. `--allow-write` adds the rest.
  `--only <tag>` narrows the list.

**skill.** `SKILL.md`, a list of operations to search with `grep`, and one file per area with a section
per operation. Read-only by default, and it names the variable of the credential, never its value.

## Security

- The specification is untrusted input. Every name and text that reaches generated code is
  checked or escaped, with tests that try to inject code.
- `$ref` to other files or URLs is refused.
- Credentials come from environment variables, never from arguments. They are sent only to the
  API's own host, dropped on redirects to another one, and never logged.
- `call` accepts only operations in the specification, and path values cannot add segments.

## Quality and release

- `rustfmt`, `clippy` with warnings as errors, `cargo deny` for licences and advisories; `unsafe`
  is forbidden in the workspace.
- Tests: the generated SDK checked with `ruff` and `ty` and used against an API in memory, and a
  document that tries to inject code. Before a release, the documents of APIs.guru by hand.
- Wheels for Linux (x86-64, ARM), macOS (Intel, Apple) and Windows, published to PyPI with trusted
  publishing from a tag. The same binaries are attached to the GitHub release.
- `kibo_fwk` gains the `openapi` extra; `kibo sdk` and `kibo mcp` run this binary.

## Licence

`MIT OR Apache-2.0`, like uv. Generated code belongs to whoever generates it and carries no licence
of ours.

## Order

1. `spec`, checked against both specifications.
2. `mcp`: usable by itself and proves the reading rules.
3. `sdk` for Python.
4. Release 0.1.0 and the `kibo_fwk` commands.
