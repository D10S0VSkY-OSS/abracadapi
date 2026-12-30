# abracadapi: design

One Rust binary that turns an OpenAPI file into an SDK (Python, TypeScript, Go or Rust), a command
line program, a running MCP server or an agent skill. Status: accepted.

```bash
uvx abracadapi build openapi.json --out my_api --lang python
uvx abracadapi cli openapi.json --out bin/my-api
uvx abracadapi mcp openapi.json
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
| Generate an SDK, in any language | under 1 s |
| Write the command line program | under 1 s |
| Start the MCP server | under 0.2 s |
| Search operations | under 50 ms |
| "create a customer" on Stripe | the right operation comes first |
| Generated SDK | no findings from the usual tools of its language |

## Not in the first version

A hosted service, and importing the generator as a Python module. No telemetry, ever.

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
  spec/        reads OpenAPI 2.0, 3.0 and 3.1 (JSON, YAML) into operations, types and credentials
  plan/        decides the names: groups, methods, options and variables
  python/ typescript/ go/ rust/   write an SDK each
  call/        calls an operation: arguments, credentials, OAuth, login and HTTP
  app/         the command line program that is generated
  mcp/         serves the operations as tools
  diff/        compares two versions of an API and says what breaks
  skill/       writes a skill that teaches an agent to call the API with curl
  cli/         the binary: `build`, `cli`, `mcp`, `skill`, `diff`, `update`, `connect`, `login`
```

The generators share only `spec` and `plan`, and never depend on each other. `mcp` and `app` make their
calls through `call`, so credentials and errors behave the same in both.

**spec.** Every definition is read once and referenced by name. Nothing is expanded or copied per
operation: that copying is what makes large specifications slow. Recursive types are normal input.
An unsupported construct becomes a warning and a loose type (`Any`), never a silent omission. A document in
2.0 is turned into 3.0 before anything reads it, so nothing else knows that 2.0 exists.

**python, typescript, go, rust.** Plain, readable code with no dependency on this project. Python uses
httpx and Pydantic; TypeScript and Go, nothing else; Rust, reqwest, serde and Tokio. The behaviour is
the same in the four, and each one has the same tests against a local server. In Python:

```python
client = Github(token="...")
issue = client.issues.create(owner="o", repo="r", title="Bug")
for issue in client.issues.list_for_repo(owner="o", repo="r"):   # follows the pages
    ...
```

- Sync and async clients, typed errors, timeouts, uploads and server-sent events.
- Retries only where repeating is safe: GET, HEAD, PUT, DELETE, or a call refused with a 429. An idempotency
  key makes any call safe. It is added alone only where the document declares the header; for the
  rest, the client has an option, because an API that ignores the key would do the work twice.
- Groups come from tags, or from the path when there are none; methods from `operationId`.
- Pages follow the `Link` header. So does cursor pagination in the style of Stripe. A file to
  declare others is left for later.
- `--check-answers`, only for TypeScript, writes the types of the answers as values too, and a small part of the runtime
  compares them. No library: the SDK keeps having no dependencies, and none can clash with the one of the person.
- `--names` gives groups and methods other names. It reads the `resources` of a `stainless.yml`, so that who comes
  from there keeps the names and there is no second format. An operation is matched by method and path.
  A group can have others: `chat.completions` is `client.chat.completions`, and its file `chat_completions`.
- `--out` must be empty or a folder this tool generated before; anything else is refused.

**Credentials.** The security schemes that the operations use, the most used first.

- The first is the option `token`; the others keep their name. OAuth with client credentials adds
  `client_id`, `client_secret` and `scopes`. Each option has its variable: `SHOP_TOKEN`.
- A client sends all the credentials that it has. If two use the same header, the first one wins.
- The OAuth token is kept until it expires. After a 401 it is asked for again, once.
- `login` is the authorization code flow with PKCE and an answer to `127.0.0.1`, on any free port. The token
  goes to a file that only its user can read, tied to the origin of the API: another document with the
  same name does not get it.
- `browser_login` is the same flow in the SDKs, only when the document has it. An SDK lives inside another
  application, so it gives a session instead of writing a file, and the session is the function that `token`
  takes. In TypeScript it is imported apart, because a web page cannot use it. The Rust one is the code of
  `login`, copied.
- AWS signs each request (SigV4). The service comes from the address in the document, and the region from
  the address in use. What is sent is exactly what is signed, so the query is written again in the order of
  the signature. A form is written whole before it is signed, so its files have to fit in memory. The
  code is copied to an SDK only when its document asks for it.

**app.** The program is a copy of this binary with the document at its end, so there is nothing to
compile and no toolchain to install. The cost: about 10 MB, and it works only on the kind of system that
wrote it. It is read-only unless it is written with `--allow-write`.

**The second day.** What is written keeps the command that wrote it, in `.abracadapi` or inside the
program, with the document as a relative path. `update` repeats those commands. There is no settings
file to learn, and a path that would show the folders of the machine is not kept.

- `diff` compares what the SDKs offer: names, arguments, types and answers. What is safe depends on the
  direction: a new optional value is fine in what is sent, and a value that may be missing breaks who
  reads it.
- A type that stops accepting or starts returning something is breaking, even if some languages would
  not notice it.
- `action.yml` runs `update` on GitHub and keeps one pull request.

**Agents.** They are users of the command line, so there is no MCP server to drive abracadapi itself.

- `connect` without a document writes the skill of this program; with one, it adds the MCP server to the
  settings of the project. It keeps what the person has there, and pins the version of abracadapi.
- `--json` is one object per command. `diff` and `update` say `breaking`, `next_version` and `changes`.
- A document at an address is saved by the commands that write, because `update` needs the old one. A
  server that is only a path gets the host that gave the document, after redirects, also in the copy.

**Publishing.** `build --publish github` writes a workflow in the repository, and the repository and the
licence in the package. It is only for who asks for it.

- The registries trust the workflow (OIDC), so no key is stored. The job that installs and compiles is
  not the one that may publish.
- The version is read from `.abracadapi` and never written in the workflow: the token of an action
  cannot change workflows, and `update` must be able to raise the version from one.
- A Go module takes its path from the repository and the folder, with `/v2` and so on from the second
  major version.

**mcp.** Over stdio or HTTP, with the official Rust SDK (`rmcp`).

- Up to 50 operations: one tool each. Above that, three tools: `search`, `describe`, `call`.
  `--tools all|search` forces either.
- Read-only by default: only GET and HEAD exist for the agent. `--allow-write` adds the rest.
  `--only <tag>` narrows the list.
- Over HTTP there are no sessions, so any copy answers any call. Whoever reaches the server acts with the
  credential of the API: without a token it only listens on this machine, and it refuses every request that
  comes from a web page. TLS is left to a proxy.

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
- Tests: each generated SDK, checked with the tools of its language and used against a local API, and
  a document that tries to inject code. Before a release, by hand: the documents of APIs.guru, and
  real servers (Kubernetes, Keycloak, LocalStack and public test APIs).
- Wheels for Linux (x86-64, ARM), macOS (Intel, Apple) and Windows, published to PyPI with trusted
  publishing from a tag. The same binaries are attached to the GitHub release.
- `kibo_fwk` gains the `openapi` extra; `kibo sdk` and `kibo mcp` run this binary.

## Licence

`MIT OR Apache-2.0`, like uv. Generated code belongs to whoever generates it and carries no licence
of ours.

## Order

1. `spec`, checked against both specifications.
2. `mcp`: usable by itself and proves the reading rules.
3. The SDK for Python, and the skill.
4. The command line program, and the SDKs for TypeScript, Go and Rust.
5. Release 0.1.0 and the `kibo_fwk` commands.
