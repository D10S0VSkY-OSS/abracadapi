/** A document that tries to put its own code in the SDK. */

import { expect, test } from "bun:test";
import {
	type ABImportOs,
	Evil,
} from "../../target/typescript/evil/src/index.js";
import { api, reply } from "./api.js";

test("the text of the document stays as text", async () => {
	const { fetch, calls } = api(() => reply({ "+1": 3, "-1": 4, 日本: "b" }));
	const client = new Evil({ fetch, baseUrl: "https://x.test", token: "k" });
	const names = Object.getOwnPropertyNames(Object.getPrototypeOf(client.evil));
	expect(names).toEqual(["constructor", "xSelf"]);
	// The name of its credential is not one that a header can have.
	await expect(client.evil.xSelf("1", "2", "3")).rejects.toThrow("not valid");
	expect(calls).toHaveLength(0);
});

test("its names reach the request as they are", async () => {
	const { fetch, calls } = api(() => reply({ "+1": 3, "-1": 4, 日本: "b" }));
	const client = new Evil({ fetch, baseUrl: "https://x.test" });
	const params = { id: "4", call: "5", qEvil: "6" };
	const answer: ABImportOs = await client.evil.xSelf("1", "2", "3", params);
	const url = new URL(calls[0]?.url ?? "");
	expect(decodeURIComponent(url.pathname)).toBe('/a/1/2/3/"{evil()}\\');
	expect(Object.fromEntries(url.searchParams)).toEqual({
		call: "5",
		'q", evil(), "': "6",
	});
	expect(await calls[0]?.json()).toEqual({ id: "4" });
	expect(calls[0]?.headers.get("content-type")).toBe('application/json; x="');
	expect([answer["+1"], answer["-1"]]).toEqual([3, 4]);
});
