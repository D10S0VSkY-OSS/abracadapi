/** Builds the request of a call. */

import {
	basic,
	type Dict,
	form,
	isObject,
	multipart,
	pairs,
} from "./values.js";

/** One operation with its values. */
export interface Call {
	method: string;
	path: string;
	query?: Dict<unknown>;
	headers?: Dict<unknown>;
	cookies?: Dict<unknown>;
	body?: unknown;
	/** How the body is written: as JSON when it is missing. */
	kind?: "form" | "multipart" | "raw";
	contentType?: string;
	/** Without values, there is no body. */
	bodyIsOptional?: boolean;
	/** The header with the key that lets the API know a call that it has already done. */
	key?: string;
	/** The type of the answer, when it is checked. */
	returns?: string;
	/** The whole address, for the next page of a list. */
	url?: URL;
}

/** A secret and where it goes. */
export interface Secret {
	place: "bearer" | "basic" | "header" | "query" | "cookie" | "aws";
	name: string;
	value: string;
}

export interface Prepared {
	url: URL;
	init: RequestInit;
}

export function prepare(
	baseUrl: string,
	call: Call,
	headers: Headers,
	secrets: Secret[],
): Prepared {
	const url = new URL(call.url ?? baseUrl + call.path);
	const { type, content } = encode(call);
	if (type !== undefined) {
		headers.set("content-type", type);
	}
	for (const [name, value] of pairs(call.headers ?? {})) {
		headers.set(name, value);
	}
	const at = (place: string): [string, string][] =>
		secrets
			.filter((one) => one.place === place)
			.map((one) => [one.name, one.value]);
	const cookies = [...pairs(call.cookies ?? {}), ...at("cookie")];
	if (cookies.length > 0) {
		headers.set("cookie", cookies.map((pair) => pair.join("=")).join("; "));
	}
	sign(headers, secrets);
	addQuery(url, [...pairs(call.query ?? {}), ...at("query")]);
	return { url, init: { method: call.method, headers, body: content } };
}

/** When two secrets use the same header, the first wins. */
function sign(headers: Headers, secrets: Secret[]): void {
	const signed = new Set<string>();
	for (const secret of secrets) {
		const header = headerOf(secret);
		if (header === undefined || signed.has(header.name)) {
			continue;
		}
		signed.add(header.name);
		try {
			headers.set(header.name, header.value);
		} catch {
			// The original error shows the secret.
			throw new TypeError(
				`the credential of "${header.name}" is not valid text`,
			);
		}
	}
}

function headerOf(secret: Secret): { name: string; value: string } | undefined {
	const { place, value } = secret;
	// Some documents ask for the word too, so people paste it.
	const token = value.replace(/^bearer /i, "");
	switch (place) {
		case "bearer":
			return { name: "authorization", value: `Bearer ${token}` };
		case "basic":
			return {
				name: "authorization",
				value: basic(value.includes(":") ? value : `${value}:`),
			};
		case "header":
			return { name: secret.name.toLowerCase(), value };
		default:
			return undefined;
	}
}

/** The new values take the place of those with the same name. */
function addQuery(url: URL, added: [string, string][]): void {
	for (const [name] of added) {
		url.searchParams.delete(name);
	}
	for (const [name, value] of added) {
		url.searchParams.append(name, value);
	}
}

function encode(call: Call): {
	type: string | undefined;
	content: BodyInit | null;
} {
	const { body, kind, contentType } = call;
	const isMissing =
		call.bodyIsOptional && Object.values(body ?? {}).every(isUndefined);
	if (body === undefined || isMissing) {
		return { type: undefined, content: null };
	}
	if (kind === undefined) {
		return {
			type: contentType ?? "application/json",
			content: JSON.stringify(body),
		};
	}
	if (kind === "multipart") {
		// `fetch` writes the type, with the mark between the parts.
		return { type: undefined, content: multipart(body) };
	}
	const content =
		kind === "form" && isObject(body)
			? new URLSearchParams(form(body)).toString()
			: (body as BodyInit);
	return { type: contentType, content };
}

function isUndefined(value: unknown): boolean {
	return value === undefined;
}
