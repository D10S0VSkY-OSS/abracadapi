/** The compiled SDK in Node, against a real server. */

import assert from "node:assert/strict";
import { createServer } from "node:http";
import { Bank } from "../../target/typescript/bank/dist/index.js";
import { Club } from "../../target/typescript/club/dist/index.js";
import { browserLogin } from "../../target/typescript/club/dist/login.js";
import {
	ConnectionFailed,
	Shop,
} from "../../target/typescript/shop/dist/index.js";

const item = { id: "1", kind: "toy" };
const answers = {
	"GET /items": [200, [item], { link: '</items?page=2>; rel="next"' }],
	"GET /items?page=2": [200, [{ ...item, id: "2" }], {}],
	"GET /items/old": [307, null, { location: "/items/1" }],
	"GET /items/1": [200, item, {}],
	"GET /items/far": [302, null, { location: "http://127.0.0.2:1/" }],
	"POST /items": [200, item, {}],
	"POST /oauth/token": [200, { access_token: "t1" }, {}],
	"POST /token": [200, { access_token: "t2" }, {}],
	"GET /chat/completions": [200, [], {}],
	"GET /me": [200, { name: "Ada" }, {}],
};
const seen = [];
const server = createServer(async (request, response) => {
	const parts = await Array.fromAsync(request);
	const call = `${request.method} ${request.url}`;
	seen.push({ call, headers: request.headers, body: parts.join("") });
	if (request.url === "/chat") {
		response.end('data: {"word": "a"}\n\n');
		return;
	}
	const [status, body, headers] = answers[call] ?? [204, null, {}];
	response.writeHead(status, headers).end(body && JSON.stringify(body));
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));

const baseUrl = `http://127.0.0.1:${server.address().port}`;
const client = new Shop({ token: "secret", baseUrl });
const ids = [];
for await (const { id } of await client.items.list()) {
	ids.push(id);
}
assert.deepEqual(ids, ["1", "2"]);
assert.equal(seen[1].headers["x-key"], "secret");
assert.equal((await client.items.get("old")).id, "1");
await assert.rejects(client.items.get("far"), { status: 302 });
await client.items.create({ kind: "toy", price: null });
assert.equal(seen.at(-1).body, '{"kind":"toy","price":null}');
await client.items.uploadPhoto("1", { file: new File(["PNG"], "a.png") });
assert.match(seen.at(-1).body, /name="file"; filename="a.png"/);
for await (const { word } of await client.chat.ask({ text: "hi" })) {
	assert.equal(word, "a");
}

const bank = new Bank({ baseUrl, clientId: "me", clientSecret: "s3cret" });
assert.equal((await bank.accounts.getMe()).name, "Ada");
assert.equal(seen.at(-1).headers.authorization, "Bearer t1");

const openPage = async (address) => {
	const page = new URL(address).searchParams;
	const query = new URLSearchParams({ code: "a", state: page.get("state") });
	assert.equal(
		(await fetch(`${page.get("redirect_uri")}?${query}`)).status,
		200,
	);
};
const session = await browserLogin({ clientId: "me", baseUrl, openPage });
await new Club({ token: session.token, baseUrl }).chat.completions.list();
assert.equal(seen.at(-1).headers.authorization, "Bearer t2");
process.env.PATH = "";
await assert.rejects(browserLogin({ clientId: "me", baseUrl }), /openPage/);

server.closeAllConnections();
await new Promise((resolve) => server.close(resolve));
const alone = new Shop({ token: "secret", baseUrl, maxRetries: 0 });
await assert.rejects(alone.items.get("1"), ConnectionFailed);
console.log("node: good");
