/** Writes values the way the API expects them. */

import { UnexpectedReply } from "./errors.js";

/** Values by name. */
export interface Dict<T> {
	[key: string]: T;
}

/** The content of a file. A `File` also carries its name. */
export type Upload = Blob | ArrayBuffer | Uint8Array<ArrayBuffer>;

/** How a list or an object is written in the request. */
type Style = "comma" | "space" | "pipe" | "deep" | "json";
type Pairs = [name: string, value: string][];

const SEPARATORS = { comma: ",", space: " ", pipe: "|" };

class Styled {
	readonly value: unknown;
	readonly style: Style;

	constructor(value: unknown, style: Style) {
		this.value = value;
		this.style = style;
	}
}

/** A value that is not written as `a=1&a=2`. */
export function styled(value: unknown, style: Style): Styled {
	return new Styled(value, style);
}

/** One piece of a path: it cannot add others or go up. */
export function segment(value: unknown): string {
	const text = Array.isArray(value) ? value.map(plain).join(",") : plain(value);
	if (text === "" || text === "." || text === "..") {
		throw new TypeError(`"${text}" is not valid inside a path`);
	}
	return encodeURIComponent(text);
}

/** An object with names that cannot be written in one. */
export function record(entries: [string, unknown][]): Dict<unknown> {
	return Object.fromEntries(entries);
}

export function pairs(values: Dict<unknown>): Pairs {
	return Object.entries(values).flatMap(([name, value]) => pair(name, value));
}

export function form(values: object): Pairs {
	return Object.entries(values).flatMap(([name, value]) => nested(name, value));
}

export function multipart(body: unknown): FormData {
	const data = new FormData();
	// Some documents describe only the file, without the name of its field.
	const values = isObject(body) && !isUpload(body) ? body : { file: body };
	for (const [name, value] of Object.entries(values)) {
		appendPart(data, name, value);
	}
	return data;
}

export function isObject(value: unknown): value is Dict<unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isUpload(value: unknown): value is Upload {
	return (
		value instanceof Blob ||
		value instanceof ArrayBuffer ||
		value instanceof Uint8Array
	);
}

function appendPart(data: FormData, name: string, value: unknown): void {
	const all = Array.isArray(value) ? value : [value];
	const uploads = all.filter(isUpload);
	for (const upload of uploads) {
		const file = upload instanceof Blob ? upload : new Blob([upload]);
		data.append(name, file, file instanceof File ? file.name : name);
	}
	if (uploads.length === 0) {
		for (const [key, text] of nested(name, value)) {
			data.append(key, text);
		}
	}
}

function plain(value: unknown): string {
	return value === null || value === undefined ? "" : String(value);
}

function pair(name: string, given: unknown): Pairs {
	const { value, style } =
		given instanceof Styled ? given : { value: given, style: undefined };
	if (value === undefined || value === null) {
		return [];
	}
	if (style === "json") {
		return [[name, JSON.stringify(value)]];
	}
	if (style === "deep") {
		return nested(name, value);
	}
	if (isObject(value)) {
		return Object.entries(value)
			.filter(([, item]) => item !== undefined)
			.map(([key, item]) => [key, plain(item)]);
	}
	if (!Array.isArray(value)) {
		return [[name, plain(value)]];
	}
	return style
		? [[name, value.map(plain).join(SEPARATORS[style])]]
		: value.map((item) => [name, plain(item)]);
}

/** `a[b]=1` for an object, and `a[]=1` for a list. */
function nested(name: string, value: unknown): Pairs {
	if (value === undefined) {
		return [];
	}
	if (Array.isArray(value)) {
		return value.flatMap((item, index) => {
			const isCompound = typeof item === "object" && item !== null;
			return nested(`${name}[${isCompound ? index : ""}]`, item);
		});
	}
	if (isObject(value)) {
		return Object.entries(value).flatMap(([key, item]) =>
			nested(`${name}[${key}]`, item),
		);
	}
	return [[name, plain(value)]];
}

/** The value of `Authorization` for `user:password`. */
export function basic(pair: string): string {
	const bytes = new TextEncoder().encode(pair);
	return `Basic ${btoa(String.fromCharCode(...bytes))}`;
}

export function parse(text: string): unknown {
	try {
		return JSON.parse(text);
	} catch {
		throw new UnexpectedReply("the answer is not JSON", text);
	}
}
