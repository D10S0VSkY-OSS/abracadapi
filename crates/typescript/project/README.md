# {title}

TypeScript client, written by [api2sdk](https://github.com/D10S0VSkY-OSS/api2sdk) from the
OpenAPI document. Changes made here are lost when it is written again.

It has no dependencies and runs in Node 20.3 or later, Bun, Deno and browsers. Build it once with
`npm install && npm run build` (or the same with `bun`). Its types need TypeScript 5.7 or later.

```ts
import { {class} } from "{package}";

const client = new {class}({
{address}	token: "...", // or the variable {variable}
});
await client.{call};
```

{pages}- The values of the path go first, the rest in one object, and then the options of the call:
  `signal`, `timeout` and `headers`.
- What is not given is not sent, and `null` is sent as `null`.
- Errors are `ApiError`: `NotFound`, `TooManyRequests` and the rest have `status`, `body` and
  `headers`; `ConnectionFailed` means that there was no answer.
- Calls that are safe to repeat are tried again, twice by default (`maxRetries`).
- The types have the names of the JSON, and nothing is converted: dates are text, and whole numbers
  above 2^53 lose digits, because `JSON.parse` reads them as `number`. Fields that the document does
  not list are there too: `(item as Item & { more?: string }).more`.
- A file is a `File`, a `Blob` or bytes: `new File([bytes], "photo.png")`.

## A private certificate

In Node and Bun, without changing the code: `NODE_EXTRA_CA_CERTS=ca.pem node app.js`. In Deno, it is
`DENO_CERT=ca.pem`. The option `fetch` takes any other way to connect, such as the one of Bun:

```ts
const ca = Bun.file("ca.pem");
const options = {
	fetch: (url, init) => fetch(url, { ...init, tls: { ca } }),
};
```

## In a browser

- Whoever opens the page can read its credentials. Use short ones that belong to that person.
- The API must allow the origin of the page (CORS).
- Redirects are only followed inside the same origin, so that a credential never reaches another
  one. A browser does not say where a redirect goes, so there the call fails with `UnexpectedReply`.
