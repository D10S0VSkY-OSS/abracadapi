---
name: abracadapi
description: Turns an OpenAPI document into an SDK (Python, TypeScript, Go or Rust), a command line program, an MCP server or an agent skill, and says what a new version of the API breaks. Use when the user has an OpenAPI or Swagger file or its address and wants a client, an SDK, types, a CLI or tools for an agent, or when an API has changed and its clients have to follow.
license: MIT OR Apache-2.0
compatibility: Needs uv, or abracadapi installed. Reads OpenAPI 2.0 (Swagger), 3.0 and 3.1.
---

# abracadapi

Do not write an API client by hand when there is an OpenAPI document: generate it. Run it with
`uvx abracadapi`. Nothing asks questions, errors go to standard error with an exit code that is not
zero, and `--json` gives the result as JSON.

DOCUMENT is a file or an `https://` address. A command that writes something saves the document of an
address in the current folder, because `update` compares with it.

| The user wants | Command |
|---|---|
| A client or SDK in their code | `uvx abracadapi build DOCUMENT --lang python --out sdk/python` (or `typescript`, `go`, `rust`) |
| To call the API from the terminal | `uvx abracadapi cli DOCUMENT --out bin/shop` |
| To give the API to an agent as tools | `uvx abracadapi connect DOCUMENT --to claude` (or `codex`) |
| Those tools for other machines | `uvx abracadapi mcp DOCUMENT --name shop --http 0.0.0.0:8000`, with a token in `SHOP_SERVER_TOKEN` |
| To give it as a skill, with `curl` | `uvx abracadapi skill DOCUMENT --out .agents/skills/shop` |
| To log in with a browser | `uvx abracadapi login DOCUMENT --name shop`: a person has to say yes in the page. In an SDK, `browser_login` |
| To know what a new version breaks | `uvx abracadapi --json diff OLD NEW` |
| To bring everything up to date | `uvx abracadapi --json update --from NEW` |
| To publish the SDK by itself | add `--publish github --license MIT` to `build` |
| Method names of their own, or those of a `stainless.yml` | add `--names FILE` to `build` |
| A TypeScript SDK that checks what the API answers | add `--check-answers` to `build --lang typescript` |

## How to work

1. Look for the document first: `openapi.json`, `openapi.yaml`, or the address where the API serves it.
2. Choose the language of the project. `--out` has to be a new folder, or one that abracadapi wrote.
3. After `build`, read `AGENTS.md` and `README.md` in the new folder before writing code with the SDK.
4. If the folder already has something from abracadapi (a `.abracadapi` file), use `update`, not `build`:
   it remembers the options.

## Rules

- Never edit generated files: the next `update` loses the changes. Put your code in another folder.
- Programs, skills and MCP servers only read. Add `--allow-write` only when the user asks for an agent or a
  program that changes things.
- Ask the user before `--publish`, and which licence they want. Never choose it for them.
- Credentials go in variables such as `SHOP_TOKEN`, never in a command, a file or the chat.
- An API of AWS takes `KEY_ID:SECRET`, or the usual variables of AWS.
- When `diff` says that something breaks, tell the user what and where their code uses it, before updating.

`uvx abracadapi COMMAND --help` has every option.
