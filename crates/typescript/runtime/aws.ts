/** The signature that AWS asks for in each request, in its version 4. */

import type { Prepared } from "./request.js";
import { variable } from "./settings.js";

/** Signs a request for a service. The secret is `KEY_ID:SECRET`, with `:SESSION_TOKEN` when
 * there is one. Without it, the variables of AWS are used, and without them the request goes
 * as it is. */
export async function sign(
	{ url, init }: Prepared,
	service: string,
	given: string | undefined,
	now: Date = new Date(),
): Promise<Prepared> {
	const headers = new Headers(init.headers);
	const secret = given || fromVariables();
	if (!secret || headers.has("authorization")) {
		return { url, init };
	}
	const [id, key, ...rest] = secret.split(":");
	if (!key) {
		throw new TypeError(
			"a credential of AWS is KEY_ID:SECRET, with :SESSION_TOKEN if it has one",
		);
	}
	const { body, type } = await read(init.body);
	if (type !== undefined) {
		headers.set("content-type", type);
	}
	const payload = await hash(body);
	const time = now.toISOString().replace(/[-:]|\.\d+/g, "");
	headers.set("x-amz-date", time);
	if (rest[0]) {
		headers.set("x-amz-security-token", rest.join(":"));
	}
	if (service === "s3") {
		headers.set("x-amz-content-sha256", payload);
	}

	const target = new URL(url);
	// What is sent is what is signed.
	target.search = queryOf(url);
	const { names, text } = summary(target, init.method, headers, service);

	const steps = [time.slice(0, 8), region(url.hostname), service];
	const scope = [...steps, "aws4_request"].join("/");
	const digest = await hash(bytes(`${text}\n${payload}`));
	const last = ["AWS4-HMAC-SHA256", time, scope, digest].join("\n");
	let code = bytes(`AWS4${key}`);
	for (const step of [...steps, "aws4_request", last]) {
		code = await mac(code, bytes(step));
	}
	headers.set(
		"authorization",
		`AWS4-HMAC-SHA256 Credential=${id}/${scope}, SignedHeaders=${names}, Signature=${hex(code)}`,
	);
	return { url: target, init: { ...init, headers, body } };
}

/** The request as text, without its body, and the names of the headers that it has. */
function summary(
	url: URL,
	method: string | undefined,
	headers: Headers,
	service: string,
): { names: string; text: string } {
	const signed = [["host", url.host], ...headers]
		.filter(([name = ""]) => /^(host|content-type|x-amz-.*)$/.test(name))
		.map(([name = "", value = ""]) => [name, value.trim().replace(/\s+/g, " ")])
		.sort(([one = ""], [other = ""]) => (one < other ? -1 : 1));
	const names = signed.map(([name]) => name).join(";");
	const lines = signed.map((pair) => pair.join(":"));
	// The path is written twice, except in S3.
	const path = encode(url.pathname, service === "s3" ? "/%" : "/");
	const all = [method, path, url.search.slice(1), ...lines, "", names];
	return { names, text: all.join("\n") };
}

function queryOf(url: URL): string {
	return (
		[...url.searchParams]
			// By name and then by value: `=` goes after `-`, and would change the order.
			.map((pair) => pair.map((text) => encode(text)).join("\0"))
			.sort()
			.join("&")
			.replaceAll("\0", "=")
	);
}

/** The credential that the tools of AWS use. */
function fromVariables(): string | undefined {
	const id = variable("AWS_ACCESS_KEY_ID");
	const key = variable("AWS_SECRET_ACCESS_KEY");
	return id && key
		? `${id}:${key}:${variable("AWS_SESSION_TOKEN") ?? ""}`
		: undefined;
}

/** The one in the address, or that of the person. The addresses of AWS without one are
 * global. */
function region(host: string): string {
	const found = host
		.split(".")
		.find((label) => /^[a-z]+(-[a-z]+)+-\d+$/.test(label));
	if (found !== undefined || host.endsWith(".amazonaws.com")) {
		return found ?? "us-east-1";
	}
	return (
		variable("AWS_REGION") || variable("AWS_DEFAULT_REGION") || "us-east-1"
	);
}

/** The whole body, and its type when `fetch` is who writes it. */
async function read(
	body: BodyInit | null | undefined,
): Promise<{ body: Bytes | null; type: string | undefined }> {
	if (body === null || body === undefined) {
		return { body: null, type: undefined };
	}
	const whole = new Response(body);
	const type = whole.headers.get("content-type") ?? undefined;
	return {
		body: new Uint8Array(await whole.arrayBuffer()),
		type: body instanceof FormData ? type : undefined,
	};
}

type Bytes = Uint8Array<ArrayBuffer>;

function bytes(text: string): Bytes {
	return new TextEncoder().encode(text);
}

async function hash(data: Bytes | null): Promise<string> {
	const digest = await crypto.subtle.digest("SHA-256", data ?? bytes(""));
	return hex(new Uint8Array(digest));
}

async function mac(key: Bytes, data: Bytes): Promise<Bytes> {
	const how = { name: "HMAC", hash: "SHA-256" };
	const own = await crypto.subtle.importKey("raw", key, how, false, ["sign"]);
	return new Uint8Array(await crypto.subtle.sign("HMAC", own, data));
}

function hex(data: Bytes): string {
	return [...data].map((one) => one.toString(16).padStart(2, "0")).join("");
}

function encode(text: string, kept = ""): string {
	return [...bytes(text)]
		.map((one) => {
			const letter = String.fromCharCode(one);
			return /[A-Za-z0-9_.~-]/.test(letter) || kept.includes(letter)
				? letter
				: `%${one.toString(16).toUpperCase().padStart(2, "0")}`;
		})
		.join("");
}
