/** An API of AWS, which takes a signature in each request. */

import { expect, test } from "bun:test";
import cases from "../../crates/cli/tests/data/aws.json" with { type: "json" };
import { Files } from "../../target/typescript/files/src/index.js";
import { sign } from "../../target/typescript/files/src/runtime/aws.js";
import { api, reply } from "./api.js";

/** The signatures of the file are made by botocore. */
test.each(cases)("signs as the library of AWS: $url", async (one) => {
	const { method, body } = one;
	const headers = new Headers(Object.entries(one.headers));
	const request = { url: new URL(one.url), init: { method, headers, body } };
	const now = new Date("2026-01-02T03:04:05.678Z");
	const { init } = await sign(request, one.service, one.secret, now);
	expect(new Headers(init.headers).get("authorization")).toBe(
		one.authorization,
	);
});

test("each request is signed", async () => {
	const { fetch, calls } = api(() => reply({ name: "a" }));
	const client = new Files({ token: () => "me:key:session", fetch });
	await client.files.write("box", "a b", { name: "ñ" });
	const [call] = calls;
	expect(call?.url).toBe("https://s3.eu-west-1.amazonaws.com/box/a%20b");
	const day = call?.headers.get("x-amz-date")?.slice(0, 8);
	expect(call?.headers.get("authorization")).toStartWith(
		`AWS4-HMAC-SHA256 Credential=me/${day}/eu-west-1/s3/aws4_request`,
	);
	expect(call?.headers.get("x-amz-security-token")).toBe("session");
	expect(await call?.json()).toEqual({ name: "ñ" });
});

test("a credential without its secret is an error", async () => {
	const { fetch } = api(() => reply({}));
	const client = new Files({ token: "alone", fetch });
	await expect(client.files.read("box", "a")).rejects.toThrow("KEY_ID:SECRET");
});
