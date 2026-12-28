# api2sdk

Turn any OpenAPI file into a Python SDK, an MCP server or an agent skill. One small binary written
in Rust: no account, no telemetry, nothing to configure.

```bash
uvx api2sdk build openapi.json --out my_api      # a Python SDK
uvx api2sdk mcp openapi.json                     # an MCP server, running
uvx api2sdk skill openapi.json --out skills/my-api   # a skill for agents
```

It reads OpenAPI 3.0 and 3.1, in JSON or YAML.

## Python SDK

```python
from my_api import MyApi, NotFound

client = MyApi(token="...")  # or the variable MY_API_TOKEN
issue = client.issues.create("owner", "repo", title="Bug")

for issue in client.issues.list_for_repo("owner", "repo"):  # goes through every page
    print(issue.title)
```

`AsyncMyApi` has the same methods with `await`.

- Typed with httpx and Pydantic, and with no dependency on this project: the code is yours.
- Typed errors, timeouts, file uploads, server-sent events, and pages that follow each other.
- Tries again only what is safe to repeat: GET, HEAD, PUT, DELETE, or a call refused with a 429.
- An answer that does not match the document raises `UnexpectedReply`, with the answer in `.body`.
- `--out` has to be new, empty, or a folder that api2sdk wrote. Anything else is left alone.

## MCP server

```json
{
  "mcpServers": {
    "my-api": {
      "command": "uvx",
      "args": ["api2sdk", "mcp", "/path/to/openapi.json"],
      "env": { "API2SDK_TOKEN": "..." }
    }
  }
}
```

- Up to 50 operations, one tool each. With more, three tools: `search`, `describe` and `call`, so
  that a large API does not fill the context of the agent.
- Read-only: `--allow-write` adds the operations that create, change or delete.
- `--only TAG` offers one part of the API.

## Skill

A folder with `SKILL.md` and references, in the [Agent Skills](https://agentskills.io) format. The
agent searches the list of operations, reads one section and calls the API with `curl`. It is
read-only unless you pass `--allow-write`, and it never contains the credential.

## Speed

Measured on a laptop, from start to end of the command:

| API | Operations | Python SDK | Skill | MCP server ready |
|---|---|---|---|---|
| Stripe | 612 | 0.3 s | 0.2 s | 0.1 s |
| GitHub | 1,307 | 0.4 s | 0.3 s | 0.2 s |
| Microsoft Graph (33 MB) | 11,422 | 3.1 s | 1.5 s | 0.6 s |

Tried with the 1,515 OpenAPI 3 documents of [APIs.guru](https://apis.guru). Eleven have no
operations. For the other 1,504, `ruff` and `ty` find nothing in the SDK, every class loads, and
each method can be called, with and without `async`. Half of them take less than 10 ms.

## Security

- The document is not trusted. Its text cannot become code in the SDK, the skill or a request, and
  tests try it.
- The MCP server takes the credential from the environment, and sends it only to the host of the API.
- A value cannot add segments to a path.
- References to other files or addresses are refused.
- Descriptions reach the agent as they are. Use documents from people you trust.

## Not yet

TypeScript, MCP over HTTP, OAuth login, OpenAPI 2.0 and settings to rename methods.

## Licence

MIT or Apache-2.0, at your choice. What it writes for you is yours.
