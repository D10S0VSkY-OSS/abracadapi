/** The generated SDK of the test shop, against an API in memory. */

import { expect, test } from "bun:test";
import {
	ApiError,
	ConnectionFailed,
	type Item,
	NotFound,
	ServerError,
	Shop,
	type ShopOptions,
	UnexpectedReply,
} from "../../target/typescript/shop/src/index.js";
import { api, collect, reply } from "./api.js";

const TOY = { id: "1", kind: "toy", class: "a" };
/** Without waiting before trying again. */
const NOW = { "retry-after": "0" };

function shop(
	handler: Parameters<typeof api>[0],
	options: ShopOptions = {},
): { client: Shop; calls: Request[] } {
	const { fetch, calls } = api(handler);
	return { client: new Shop({ token: "secret", fetch, ...options }), calls };
}

test("a call carries its values and the credential", async () => {
	const { client, calls } = shop(() => reply([TOY]));
	const page = await client.items.list({
		page: 2,
		kinds: ["toy", "food"],
		filter: { min: 3 },
	});
	const url = new URL(calls[0]?.url ?? "");
	expect(url.origin + url.pathname).toBe("https://eu.shop.test/v1/items");
	expect(Object.fromEntries(url.searchParams)).toEqual({
		page: "2",
		kinds: "toy,food",
		"filter[min]": "3",
	});
	expect(calls[0]?.headers.get("x-key")).toBe("secret");
	expect(page.items[0]?.class).toBe("a");
	expect(page.hasNext).toBe(false);
});

test("what was not given is not sent and null is null", async () => {
	const { client, calls } = shop(() => reply(TOY, 201));
	await client.items.create({ kind: "toy" });
	await client.items.create({
		kind: "toy",
		price: null,
		class: "b",
		parts: [{ kind: "food" }],
	});
	expect(await calls[0]?.json()).toEqual({ kind: "toy" });
	expect(await calls[1]?.json()).toEqual({
		kind: "toy",
		price: null,
		class: "b",
		parts: [{ kind: "food" }],
	});
	expect(calls[0]?.headers.get("content-type")).toBe("application/json");
	// @ts-expect-error: the document does not list this value.
	await client.items.create({ kind: "car" });
});

test("values and fields outside the document are kept", async () => {
	const { client } = shop(() => reply({ ...TOY, kind: "new", more: 1 }));
	const item = await client.items.get("1");
	expect(item.kind).toBe("new");
	expect((item as Item & { more?: number }).more).toBe(1);
});

test("a path value cannot change the operation", async () => {
	const { client, calls } = shop(() => reply(TOY));
	await client.items.get("a/../b?c#d");
	expect(calls[0]?.url).toBe(
		"https://eu.shop.test/v1/items/a%2F..%2Fb%3Fc%23d",
	);
	for (const wrong of ["", ".", ".."]) {
		await expect(client.items.get(wrong)).rejects.toThrow(TypeError);
	}
	expect(calls).toHaveLength(1);
});

test("pages follow the link only on the same origin", async () => {
	const next = (url: string) => ({ link: `<${url}>; rel="next"` });
	const { client, calls } = shop((request) => {
		const page = new URL(request.url).searchParams.get("page");
		const others = ["https://evil.test/items", "http://eu.shop.test/v1/items"];
		const links = ["/v1/items?page=2", others[0] ?? "", others[1] ?? ""];
		return reply(
			[{ ...TOY, id: page }],
			200,
			next(links[Number(page) - 1] ?? ""),
		);
	});
	const page = await client.items.list({ page: 1 });
	expect(page.items).toHaveLength(1);
	expect(page.hasNext).toBe(true);
	expect((await collect(page)).map((item) => item.id)).toEqual(["1", "2"]);
	expect(calls[1]?.headers.get("x-key")).toBe("secret");
	expect((await client.items.list({ page: 3 })).hasNext).toBe(false);
});

test("a redirect to another origin is not followed", async () => {
	const { client, calls } = shop(() =>
		reply(null, 302, { location: "https://evil.test/" }),
	);
	await expect(client.items.get("1")).rejects.toThrow(ApiError);
	expect(calls).toHaveLength(1);
});

test("a redirect inside the origin keeps the credential", async () => {
	const { client, calls } = shop((request) =>
		request.url.endsWith("/new")
			? reply(TOY)
			: reply(null, 303, { location: "/v1/new" }),
	);
	await client.items.create({ kind: "toy" });
	expect(calls.map((call) => call.method)).toEqual(["POST", "GET"]);
	expect(calls[1]?.headers.get("x-key")).toBe("secret");
	expect(calls[1]?.headers.get("content-type")).toBeNull();
});

test("a browser that hides a redirect gives an error", async () => {
	const hidden = Object.defineProperty(new Response(), "type", {
		value: "opaqueredirect",
	});
	const { client, calls } = shop(() => hidden);
	await expect(client.items.get("1")).rejects.toThrow(UnexpectedReply);
	expect(calls).toHaveLength(1);
});

test("only safe calls are repeated", async () => {
	const { client, calls } = shop(() => reply(null, 503, NOW));
	await expect(client.items.get("1")).rejects.toThrow(ServerError);
	await expect(client.items.create({ kind: "toy" })).rejects.toThrow(
		ServerError,
	);
	expect(calls.map((call) => call.method)).toEqual([
		"GET",
		"GET",
		"GET",
		"POST",
	]);
});

test("a call with a key is repeated with the same one", async () => {
	const answers = Array.from({ length: 10 }, (_, at) =>
		at % 2 === 0 ? reply(null, 503, NOW) : reply(TOY),
	);
	const next = (): Response => answers.shift() ?? reply(null, 500);
	const { client, calls } = shop(next, {
		idempotencyHeader: "Idempotency-Key",
	});
	const file = new Uint8Array(1);
	await client.items.uploadPhoto("1", { file });
	await client.items.uploadPhoto("1", { file });
	await client.items.uploadPhoto("1", { file, idempotencyKey: "mine" });
	await client.items.create({ kind: "toy" });
	const headers = { "idempotency-key": "other" };
	await client.items.create({ kind: "toy" }, { headers });
	const keys = calls.map((call) => call.headers.get("idempotency-key"));
	expect(keys[0]).toMatch(/^.{8}-.{4}-4.{3}-a.{3}-.{12}$/);
	expect(keys[1]).toBe(keys[0]);
	expect(keys[2]).not.toBe(keys[0]);
	expect(keys.slice(4, 6)).toEqual(["mine", "mine"]);
	expect(keys[6]?.length).toBe(36);
	expect(keys[7]).toBe(keys[6]);
	expect(keys.slice(8)).toEqual(["other", "other"]);
});

test("the original response is there", async () => {
	const answers = [reply(null, 503, NOW), reply(TOY, 200, { "x-id": "7" })];
	const { client } = shop(() => answers.shift() ?? reply(null, 404));
	const seen: Response[] = [];
	const onResponse = (response: Response): void => void seen.push(response);
	await client.items.get("1", { onResponse });
	await expect(client.items.get("1", { onResponse })).rejects.toThrow(NotFound);
	expect(seen.map((one) => one.status)).toEqual([200, 404]);
	expect(seen[0]?.headers.get("x-id")).toBe("7");
});

test("a refused call is repeated, unless it asks to wait too long", async () => {
	const answers = [reply(null, 429, NOW), reply(TOY)];
	const { client } = shop(() => answers.shift() ?? reply(null, 500));
	expect((await client.items.create({ kind: "toy" })).id).toBe("1");
	const long = shop(() => reply(null, 429, { "retry-after": "61" }));
	await expect(long.client.items.get("1")).rejects.toThrow("HTTP 429");
	expect(long.calls).toHaveLength(1);
});

test("errors", async () => {
	const failing = shop(
		() => {
			throw new Error("no route to ?key=secret");
		},
		{ maxRetries: 0 },
	);
	const failure = failing.client.items.get("1");
	await expect(failure).rejects.toThrow(ConnectionFailed);
	await expect(failure).rejects.toThrow("no route to ?key=***");

	const { client } = shop(() => reply({ why: "gone" }, 404, { "x-id": "7" }));
	const error: unknown = await client.items.get("1").catch((error) => error);
	expect(error).toBeInstanceOf(NotFound);
	expect(error).toBeInstanceOf(ApiError);
	expect(error).toMatchObject({ status: 404, body: { why: "gone" } });
	expect((error as NotFound).headers.get("x-id")).toBe("7");
	expect((error as NotFound).name).toBe("NotFound");

	const text = shop(() => new Response("hello"));
	await expect(text.client.items.get("1")).rejects.toThrow(UnexpectedReply);
	await expect(text.client.items.list()).rejects.toThrow(UnexpectedReply);
});

test("a secret that a header cannot carry is not shown", async () => {
	const { client } = shop(() => reply(TOY), { token: "sécrèt\nñ" });
	const error: unknown = await client.items.get("1").catch((error) => error);
	expect(error).toBeInstanceOf(TypeError);
	expect(Bun.inspect(error)).not.toContain("crèt");
});

test("a call stops after its time, or when it is told", async () => {
	const never = (request: Request) =>
		new Promise<Response>((_, reject) => {
			const stop = () => reject(request.signal.reason);
			request.signal.addEventListener("abort", stop);
		});
	const { client, calls } = shop(never, { maxRetries: 1 });
	const late = client.items.create({ kind: "toy" }, { timeout: 20 });
	await expect(late).rejects.toThrow("no answer in 20 ms");
	const stop = new AbortController();
	const stopped = client.items.get("1", { signal: stop.signal });
	await Bun.sleep(5);
	stop.abort(new Error("enough"));
	await expect(stopped).rejects.toThrow("enough");
	expect(calls).toHaveLength(2);
	const again = client.items.get("1", { signal: stop.signal });
	await expect(again).rejects.toThrow("enough");
	expect(calls).toHaveLength(2);
});

test("a file and its fields", async () => {
	const { client, calls } = shop(() => new Response(null, { status: 204 }));
	const file = new File(["PNG"], "a.png");
	await client.items.uploadPhoto("1", { file, note: "ñ" });
	await client.items.uploadPhoto("1", { file: new TextEncoder().encode("x") });
	const sent = await calls[0]?.formData();
	expect(sent?.get("file")).toMatchObject({ name: "a.png" });
	expect(sent?.get("note")).toBe("ñ");
	const bare = await calls[1]?.formData();
	expect(bare?.get("file")).toMatchObject({ name: "file" });
});

test("events arrive one by one", async () => {
	const parts = [
		'data: {"word":\r',
		'\ndata: "ñ"}\n',
		'\n: ping\n\ndata: {"word": "b"}\r\r',
		"data: [DONE]\n\n",
	];
	const bytes = parts.map((part) => new TextEncoder().encode(part));
	let isCancelled = false;
	const stream = () =>
		new ReadableStream<Uint8Array>({
			start: (controller) => {
				for (const byte of bytes.flatMap((part) => [...part])) {
					controller.enqueue(new Uint8Array([byte]));
				}
			},
			cancel: () => {
				isCancelled = true;
			},
		});
	const { client, calls } = shop(() => new Response(stream()));
	const words: (string | undefined)[] = [];
	for await (const event of await client.chat.ask({ text: "hi" })) {
		words.push(event.word);
		if (words.length === 2) {
			break;
		}
	}
	expect(words).toEqual(["ñ", "b"]);
	expect(isCancelled).toBe(true);
	expect(calls[0]?.headers.get("accept")).toBe("text/event-stream");
});

test("events that stop before their end", async () => {
	const { client } = shop(() => {
		const parts = [new TextEncoder().encode('data: {"word": "a"}\n\n')];
		const pull = (controller: ReadableStreamDefaultController) => {
			const part = parts.shift();
			if (part) {
				controller.enqueue(part);
			} else {
				controller.error(new Error("cut"));
			}
		};
		return new Response(new ReadableStream({ pull }));
	});
	const events = await client.chat.ask({ text: "hi" });
	expect((await events.next()).value).toEqual({ word: "a" });
	await expect(events.next()).rejects.toThrow(ConnectionFailed);
});

test("more headers, of the client and of one call", async () => {
	const { client, calls } = shop(() => reply(TOY), {
		headers: { "x-a": "1", "x-b": "1" },
	});
	await client.items.get("1", { headers: { "x-b": "2", "x-key": "other" } });
	const headers = calls[0]?.headers;
	expect(headers?.get("x-a")).toBe("1");
	expect(headers?.get("x-b")).toBe("2");
	expect(headers?.get("x-key")).toBe("secret");
});
