/** The SDKs written with `--check-answers`. */

import { expect, test } from "bun:test";
import { Shop } from "../../target/typescript/checked/src/index.js";
import { checker } from "../../target/typescript/checked/src/runtime/check.js";
import { Odd } from "../../target/typescript/checked-odd/src/index.js";
import { api, collect, reply } from "./api.js";

const TOY = { id: "1", kind: "toy" };

function shop(answer: unknown): Shop {
	const { fetch } = api(() => reply(answer));
	return new Shop({ token: "secret", fetch });
}

async function problem(call: Promise<unknown>): Promise<string> {
	const error = await call.then(
		() => undefined,
		(error: Error) => error,
	);
	expect(error?.name).toBe("UnexpectedReply");
	return error?.message ?? "";
}

test("an answer that matches arrives as it is", async () => {
	const good = { ...TOY, kind: "new", price: null, class: null, more: [1] };
	expect(await shop({ ...good, parent: TOY }).items.get("1")).toEqual({
		...good,
		parent: TOY,
	} as never);
});

test("one that does not match says which field", async () => {
	for (const [answer, text] of [
		[{ id: 1, kind: "toy" }, "id is not string"],
		[{ id: "1" }, "kind is missing"],
		[{ ...TOY, price: "9" }, "price is not number"],
		[{ ...TOY, parent: { id: "2" } }, "parent.kind is missing"],
		[[TOY], "it is not Item"],
	] as const) {
		expect(await problem(shop(answer).items.get("1"))).toBe(
			`the answer is not as documented: ${text}`,
		);
	}
});

test("the items of every page are checked", async () => {
	expect((await shop([TOY]).items.list()).items).toHaveLength(1);
	const text = await problem(shop([TOY, { id: "2" }]).items.list());
	expect(text).toEndWith("[1].kind is missing");
	expect(await problem(shop({}).items.list())).toEndWith("it is not a list");

	const pages = [
		{ data: [{ id: "a" }], has_more: true },
		{ data: [{ id: 7 }], has_more: false },
	];
	const { fetch } = api(() => reply(pages.shift()));
	const odd = new Odd({ baseUrl: "https://a.test", fetch });
	const all = odd.notes.list().then(collect);
	expect(await problem(all)).toEndWith("[0].id is not string");
});

test("each event is checked", async () => {
	const { fetch } = api(() => new Response('data: {"word": 1}\n\n'));
	const client = new Shop({ token: "secret", fetch });
	const words = client.chat.ask({ text: "?" }).then(collect);
	expect(await problem(words)).toEndWith("word is not string");
});

test("types inside others", () => {
	const check = checker({
		Tree: "Dict<Tree>",
		Both: { all: "(string | number)[][]", "a b": "?Dict<(Tree | null)[]>" },
	});
	const fails = (value: unknown, type: string) => () => check(value, type);
	expect(fails({ all: [["a", 1], []] }, "Both")).not.toThrow();
	expect(fails({ all: [["a", true]] }, "Both")).toThrow("all[0][1] is not");
	expect(fails({ all: [], "a b": { x: [{ y: 1 }] } }, "Both")).toThrow(
		"a b.x[0].y is not",
	);
	expect(fails({ a: { b: {} } }, "Tree")).not.toThrow();
	expect(fails({ a: { b: null } }, "Tree")).toThrow("a.b is not an object");
	// What every object has is not a field of the answer.
	expect(() => checker({ A: { toString: "string" } })({}, "A")).toThrow(
		"toString is missing",
	);
});
