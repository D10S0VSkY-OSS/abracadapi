<!-- mcp-name: io.github.D10S0VSkY-OSS/abracadapi -->
# abracadapi

**Your API already has an OpenAPI file. In one second it can also have a command line, an SDK and tools for
your agent.**

![A terminal: the SDK of Stripe in Python takes 0.18 seconds, a command line program 0.12, and diff says what breaks](https://raw.githubusercontent.com/D10S0VSkY-OSS/abracadapi/main/docs/demo.gif)

## Try it now

Nothing to install, no account and no key. With [uv](https://docs.astral.sh/uv/), paste this:

```bash
uvx abracadapi cli https://petstore3.swagger.io/api/v3/openapi.json --out petstore
./petstore pet find-pets-by-status --status available
```

That is a real program calling a real API. Now change the address for the one of your API, and choose:

| You want | Run |
|---|---|
| Your coding agent to use the API | `uvx abracadapi connect openapi.json --to claude` (or `codex`) |
| A typed client | `uvx abracadapi build openapi.json --lang python --out sdk` (or `typescript`, `go`, `rust`) |
| To know what a new version breaks | `uvx abracadapi diff old.json new.json` |

Agents only get the operations that read, until you add `--allow-write`. There is no telemetry, and the code
that it writes is yours.

**Did your API break it?** [Tell us which one](https://github.com/D10S0VSkY-OSS/abracadapi/issues/new). Petstore
did not work in 0.1.0: somebody told us, and 0.1.1 fixed it the same day.

## Install

```bash
uvx abracadapi --help          # nothing to install, with uv
uv tool install abracadapi     # to have the command `abracadapi`; also `pip install abracadapi`
```

It is a single binary for Linux, macOS and Windows. When a version has no ready-made package for a
machine, the same commands compile it and need [Rust](https://rustup.rs). To compile the
latest code, with [Rust](https://rustup.rs): `uv tool install git+https://github.com/D10S0VSkY-OSS/abracadapi`.

## What it does

| You want | Command |
|---|---|
| An SDK | `abracadapi build openapi.json --lang python --out sdk/python` (or `typescript`, `go`, `rust`) |
| A program for the terminal | `abracadapi cli openapi.json --out bin/shop` |
| An MCP server | `abracadapi mcp openapi.json --name shop` |
| A skill for agents | `abracadapi skill openapi.json --out skills/shop` |
| The API in your coding agent | `abracadapi connect openapi.json --to claude` (or `codex`) |
| To log in with a browser | `abracadapi login openapi.json --name shop` |
| To know what a new version breaks | `abracadapi diff old.json new.json` |
| Everything up to date | `abracadapi update --from new.json` |

It reads OpenAPI 2.0 (Swagger), 3.0 and 3.1, in JSON or YAML, from a file or an address. The document of
an address is saved next to what it writes, so that `update` can compare with it. If its server is only a
path, such as `/api/v3`, the host is the one of the address; from a file, it asks for `--base-url`.

## For coding agents

```bash
abracadapi connect --to claude                 # the agent learns to use abracadapi (or codex)
abracadapi connect openapi.json --to claude    # the agent can call this API, read-only
```

The first one writes a skill in the project: from then on, the agent generates the client instead of
writing it by hand, and says what a new version of the API breaks before touching the code. The second
adds the MCP server to `.mcp.json` or `.codex/config.toml`, next to those that you have. Both are files
that a team can share, and the credentials stay in variables such as `SHOP_TOKEN`.

For any other agent, the skill alone: `npx skills add D10S0VSkY-OSS/abracadapi`.

- [`llms.txt`](https://github.com/D10S0VSkY-OSS/abracadapi/blob/main/llms.txt) has the commands and the rules in one page, to paste or to fetch.
- `--json` gives the result of every command as JSON. Nothing asks questions.
- Each SDK has an `AGENTS.md` that says where things are and what not to edit.

## SDKs

The four have the same operations and behave the same way, each in the style of its language. They do
not depend on this project: the code is yours.

- Typed errors, timeouts, file uploads, server-sent events, and pages that follow each other.
- Tries again only what is safe to repeat: GET, HEAD, PUT, DELETE, or a call refused with a 429. Also a
  POST with an idempotency key: when the document has that header, each call gets its own key, the
  same in every attempt. For an API that has it but does not document it, such as Stripe, there is an
  option in the client.
- The original response, with its status and headers, whenever you ask for it.
- Every argument and every answer has its type. While it runs, Python (with Pydantic) and Rust (with
  serde) also check the answer, and one that does not match the document is an error that carries it.
  Go checks the types but not what is missing. TypeScript trusts the API, as `fetch` does,
  unless you ask for the check below.
- `--out` has to be new, empty, or a folder that abracadapi wrote. Anything else is left alone.

**Python**, with httpx and Pydantic. `AsyncMyApi` has the same methods with `await`.

```python
from my_api import MyApi, NotFound

client = MyApi(token="...")  # or the variable MY_API_TOKEN
issue = client.issues.create("owner", "repo", title="Bug")

for issue in client.issues.list_for_repo("owner", "repo"):  # goes through every page
    print(issue.title)
```

**TypeScript**, with no dependencies, for Node 20.3 or later, Bun and the browser. In React, call it
from TanStack Query or from an effect. A secret token belongs in a server, never in a page.

```ts
import { MyApi, NotFound } from "my-api";

const client = new MyApi({ token: "..." });
const issue = await client.issues.create("owner", "repo", { title: "Bug" });

for await (const issue of await client.issues.listForRepo("owner", "repo")) console.log(issue.title);
```

With `--check-answers`, the client also checks each answer while the program runs, and one that does not
match the document is an `UnexpectedReply` that says which field: `[3].price is not number`. It still has no
dependencies. New fields and new values are fine, and so is `null` in an optional field.

```bash
abracadapi build openapi.json --lang typescript --check-answers --out sdk/typescript
```

**Go**, with the standard library only. `--package github.com/acme/myapi` gives the module path.

```go
client, err := myapi.New(myapi.WithToken("..."))
issue, err := client.Issues.Create(ctx, "owner", "repo", myapi.IssuesCreateParams{Title: "Bug"})
if errors.Is(err, myapi.ErrNotFound) { ... }

page, err := client.Issues.ListForRepo(ctx, "owner", "repo", myapi.IssuesListForRepoParams{})
for issue, err := range page.All(ctx) { ... }
```

**Rust**, with reqwest, serde and Tokio.

```rust
let client = MyApi::builder().token("...").build()?;
let issue = client.issues().create("owner", "repo", IssuesCreate::new("Bug")).await?;

let mut page = client.issues().list_for_repo("owner", "repo", Default::default()).await?;
while let Some(issue) = page.next().await { println!("{}", issue?.title); }
```

**Your own names.** Groups come from the tags and methods from `operationId`. To choose others, or to keep
those of an SDK made with Stainless, pass a file. A `stainless.yml` serves as it is:

```bash
abracadapi build openapi.json --names stainless.yml --out sdk/python
```

```yaml
resources:
  customers:
    methods:
      find: get /v1/customers/{id}      # client.customers.find(...)
    subresources:
      cards:
        methods:
          list: get /v1/customers/{id}/cards    # client.customers.cards.list(...)
```

Only `resources`, with its `methods` and `subresources`, is read, at any depth. What is not in the file keeps its
automatic name, and `update` remembers the file.

## Command line program

```bash
abracadapi cli openapi.json --allow-write --out bin/shop

export SHOP_TOKEN=...
bin/shop items list --page 2
bin/shop items create --kind toy --price 9.5   # or --body @item.json
bin/shop completion zsh
```

One file that runs by itself, on the kind of system where it was written. Nothing is compiled, so it
is ready in under a second for most APIs. It is read-only unless you pass `--allow-write`. When the
API answers with an error, so does the program: its exit code is not zero.

## When the API changes

```bash
abracadapi diff old.json new.json     # what changed, what it breaks and the next version
abracadapi update --from new.json     # the same, and writes everything again
```

`update` finds the SDKs, skills and programs inside the folder and repeats the command that wrote each
one, so there are no options to remember. It puts the new document in the place of the old one and
raises the version of the SDKs: a major one when something breaks, a minor one when there is something
new. Files of yours next to the generated ones stay; changes inside the generated ones are lost.

To have it done every day, with a pull request that says what changed:

```yaml
on:
  schedule: [{ cron: "0 6 * * *" }]
permissions: { contents: write, pull-requests: write }
jobs:
  update:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: D10S0VSkY-OSS/abracadapi@v0.4.0
        with: { document-url: "https://api.example.com/openapi.json" }
```

The repository has to let GitHub Actions create pull requests (Settings, Actions, General).

## Publishing

```bash
abracadapi build openapi.json --lang python --out sdk/python --publish github --license MIT
```

Inside a git repository, this also writes `.github/workflows/publish-sdk-python.yml`. It tests the
package on every push, and publishes it when a new version reaches the default branch. With `update`,
the whole way is: the API changes, a pull request arrives with the next version, you merge it, and the
package is out.

| | Goes to | Once, before the first time |
|---|---|---|
| Python | PyPI | Register the workflow in PyPI |
| TypeScript | npm | Publish the first version by hand, then register the workflow |
| Rust | crates.io | The same. It needs a licence |
| Go | A tag in the repository | Nothing |

The first lines of the workflow have the exact steps. There are no keys to keep: the registries trust the
workflow. The licence is yours to choose, and without `--license` the package has none.

## Credentials

The document decides the options. Each one has its variable, such as `SHOP_TOKEN`.

| In the document | What you give |
|---|---|
| Bearer or JWT | `token`. In the SDKs it can also be a function that returns a fresh one |
| API key, in a header, the query or a cookie | `token` |
| Basic | `token`, as `user:password` |
| AWS signature (SigV4) | `token`, as `KEY_ID:SECRET`, or the variables of AWS: `AWS_ACCESS_KEY_ID` and the rest |
| OAuth 2.0 or OpenID Connect, with a person | `login`, for the program and the MCP server, and `browser_login` in the SDKs |
| OAuth 2.0, client credentials | `client_id`, `client_secret` and `scopes`. The token is asked for, kept and renewed |
| Several | the main one is `token`, and the others have their own name. All that you give are sent |

- Credentials go only to the host of the API. OAuth tokens are asked for over HTTPS, or on localhost.
- For a private certificate authority, the program and the MCP server have `--ca-cert`, and the SDKs
  take your own HTTP client. In Node, use `NODE_EXTRA_CA_CERTS`.

### Login with a browser

```bash
export SHOP_CLIENT_ID=...                      # what the API gave to your application
abracadapi login openapi.json --name shop      # or `shop login`, in the program
```

It opens the page of the API, waits for your yes, and keeps the token in a file of your user that nobody
else can read. `mcp --name shop` and the program `shop` use it from then on, and renew it. It is the
authorization code flow with PKCE, and the token is only for that API. If the API accepts one address
for the answer, choose it with `--port`: `http://127.0.0.1:PORT/callback`. `logout` forgets it.

The SDKs do it too, for a program that runs on the machine of the person. They keep the token in memory
and renew it, and never write it anywhere: the refresh token is yours to keep, or not.

```python
session = my_api.browser_login("client id", scopes="read")   # opens the page and waits
client = MyApi(token=session)
session.refresh_token                                        # the next time, no browser
```

| | |
|---|---|
| TypeScript | `import { browserLogin } from "my-api/login"`, and `new MyApi({ token: session.token })` |
| Go | `myapi.BrowserLogin{ClientID: "..."}.Ask(ctx)`, and `myapi.WithTokenFunc(session.Token)` |
| Rust | `MyApi::browser_login().client_id("...").ask().await?`, and `.token_from(session.source())` |

## MCP server

`connect` writes this for Claude Code and Codex. For any other agent:

```json
{
  "mcpServers": {
    "my-api": {
      "command": "uvx",
      "args": ["abracadapi", "mcp", "/path/to/openapi.json", "--name", "my-api"],
      "env": { "MY_API_TOKEN": "..." }
    }
  }
}
```

- Up to 50 operations, one tool each. With more, three tools: `search`, `describe` and `call`, so
  that a large API does not fill the context of the agent.
- Read-only: `--allow-write` adds the operations that create, change or delete.
- `--only TAG` offers one part of the API, and `--header 'X-Tenant: a'` goes with every call.

### Over HTTP

```bash
export SHOP_SERVER_TOKEN=$(openssl rand -hex 32)
abracadapi mcp openapi.json --name shop --http 0.0.0.0:8000
```

The tools are in `/mcp`, and `/health` says whether it is alive. Without a token it only listens on your
machine, because whoever reaches it acts with your credential. No web page can call it. It keeps no
sessions, so there can be several copies behind a load balancer. Put a proxy with TLS in front of it.

### On Glama

[![abracadapi MCP server](https://glama.ai/mcp/servers/D10S0VSkY-OSS/abracadapi/badges/score.svg)](https://glama.ai/mcp/servers/D10S0VSkY-OSS/abracadapi)

Its [page on Glama](https://glama.ai/mcp/servers/D10S0VSkY-OSS/abracadapi) shows the tools of the server and its
score, and the [MCP Inspector](https://glama.ai/mcp/inspector) tries a server before you install it.

## Skill

A folder with `SKILL.md` and references, in the [Agent Skills](https://agentskills.io) format. The
agent searches the list of operations, reads one section and calls the API with `curl`. It is
read-only unless you pass `--allow-write`, and it never contains the credential.

## Speed

Measured on a laptop, from start to end of the command:

| | Stripe | GitHub | Microsoft Graph |
|---|---|---|---|
| Operations | 612 | 1,307 | 18,243 |
| Document | 8 MB, JSON | 15 MB, JSON | 45 MB, YAML |
| Python SDK | 0.3 s | 0.3 s | 5.2 s |
| TypeScript SDK | 0.3 s | 0.3 s | 5.4 s |
| Go SDK | 0.5 s | 0.4 s | 5.4 s |
| Rust SDK | 0.5 s | 0.4 s | 6.5 s |
| Command line program | 0.2 s | 0.4 s | 3.8 s |
| Skill | 0.1 s | 0.2 s | 3.5 s |
| MCP server ready | 0.1 s | 0.1 s | 2.7 s |

## Tests

- **2,509 APIs**: all the documents of [APIs.guru](https://apis.guru) that have operations, 1,005 of them in
  OpenAPI 2.0. `ruff` and `ty` find nothing in the Python SDK, nor `gofmt` and `go vet` in the Go
  one, nor `tsc` in the TypeScript one. Rust takes longer to compile: `clippy` finds nothing in the
  753 tried.
- **Real servers**: the four SDKs, the program and the MCP server create, change and delete things in
  Kubernetes, Keycloak, AWS Lambda (on LocalStack), an S3 server (RustFS), Petstore and Restful Booker. Between them they
  ask for a JWT, OAuth, a login with a browser, an API key, a cookie, basic credentials or a signature.
- **Signatures**: the four languages give the same as botocore, the library of AWS.

## Security

- The document is not trusted. Its text cannot become code in the SDK, the skill or a request, and
  tests try it in the four languages.
- The MCP server takes the credential from the environment or from the login, and sends it only to the
  host of the API.
- A value cannot add segments to a path.
- References to other files or addresses are refused.
- Descriptions reach the agent as they are. Use documents from people you trust.

## Not yet

- A login with a browser for who connects to the MCP server over HTTP.
- A session of `browser_login` that the API ends before its time is not renewed by itself: the call is a 401.

## Contributing

The most useful thing is an API that fails: open an issue with the address of its document. To write code,
the list above is a good place to start.

[`AGENTS.md`](https://github.com/D10S0VSkY-OSS/abracadapi/blob/main/AGENTS.md) says where things are and how to check a change, for people too.
[`docs/design.md`](https://github.com/D10S0VSkY-OSS/abracadapi/blob/main/docs/design.md) has the reasons.

## Licence

MIT or Apache-2.0, at your choice. What it writes for you is yours.
