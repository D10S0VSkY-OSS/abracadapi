/** Bodies, styles and pages that the other documents do not have. */

import { expect, test } from "bun:test";
import { Odd } from "../../target/typescript/odd/src/index.js";
import {
	form,
	multipart,
} from "../../target/typescript/odd/src/runtime/values.js";
import { api, collect, reply } from "./api.js";

const baseUrl = "https://odd.test/base/";

test("values go where the document says, as it says", async () => {
	const { fetch, calls } = api(() => reply({ data: [], has_more: false }));
	await new Odd({ baseUrl, fetch }).notes.list({
		tags: ["a", "b"],
		where: { a: [1] },
		then_: "t",
		xIds: [1, 2],
		session: "s",
	});
	const url = new URL(calls[0]?.url ?? "");
	expect(url.pathname).toBe("/base/notes");
	expect([...url.searchParams]).toEqual([
		["tags", "a|b"],
		["where", '{"a":[1]}'],
		["then", "t"],
	]);
	expect(calls[0]?.headers.get("x-ids")).toBe("1,2");
	expect(calls[0]?.headers.get("cookie")).toBe("session=s");
});

test("pages with a cursor go on after the last item", async () => {
	const { fetch, calls } = api((request) => {
		const after = new URL(request.url).searchParams.get("starting_after");
		return after === "b"
			? reply({ data: [{ id: "c" }], has_more: false })
			: reply({ data: [{ id: "a" }, { id: "b" }], has_more: true });
	});
	const client = new Odd({ baseUrl, fetch });
	const notes = await client.notes.list({ endingBefore: "z", tags: ["x"] });
	expect(notes.items).toHaveLength(2);
	expect((await collect(notes)).map((note) => note.id)).toEqual([
		"a",
		"b",
		"c",
	]);
	expect(new URL(calls[1]?.url ?? "").search).toBe("?starting_after=b&tags=x");
});

test("a page whose items have no id is the last one", async () => {
	const { fetch } = api(() => reply({ data: [{}], has_more: true }));
	const notes = await new Odd({ baseUrl, fetch }).notes.list();
	expect(notes.hasNext).toBe(false);
});

test("a patch keeps its type, and without values there is no body", async () => {
	const { fetch, calls } = api(() => new Response("done"));
	const client = new Odd({ baseUrl, fetch });
	expect(await client.notes.patch(7, { size: null, proto: "p" })).toBe("done");
	await client.notes.patch(7);
	expect(calls[0]?.url).toBe("https://odd.test/base/notes/7");
	expect(await calls[0]?.text()).toBe('{"__proto__":"p","size":null}');
	const types = calls.map((call) => call.headers.get("content-type"));
	expect(types).toEqual(["application/merge-patch+json", null]);
	expect(calls[1]?.body).toBeNull();
});

test("a form writes what is inside, and a file goes as it is", async () => {
	const { fetch, calls } = api(() => new Response(new Uint8Array([1, 255])));
	const client = new Odd({ baseUrl, fetch });
	await client.notes.replace(7, { lines: [{ text: "a b" }], tags: ["x", "y"] });
	const sent = new URLSearchParams(await calls[0]?.text());
	expect([...sent]).toEqual([
		["lines[0][text]", "a b"],
		["tags[]", "x"],
		["tags[]", "y"],
	]);
	const bytes = await client.files.send({ body: new Uint8Array([2, 254]) });
	expect(bytes).toEqual(new Uint8Array([1, 255]));
	expect(await calls[1]?.bytes()).toEqual(new Uint8Array([2, 254]));
	expect(calls[1]?.headers.get("content-type")).toBe("application/pdf");
});

test("a body that is only a file, and values inside others", () => {
	expect(multipart(new Blob(["PNG"])).get("file")).toBeInstanceOf(File);
	expect(form({ a: { b: null, c: undefined }, d: true })).toEqual([
		["a[b]", ""],
		["d", "true"],
	]);
});
