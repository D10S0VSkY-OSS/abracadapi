/** Checks an answer while the program runs. TypeScript only checks the code. */

import { UnexpectedReply } from "./errors.js";
import type { Check } from "./settings.js";
import { isObject } from "./values.js";

/** The fields of each type, or what its name stands for. One that starts with `?` may
 * be missing. */
export type Checks = Record<string, string | Record<string, string>>;

/** Says what is wrong with a value, or nothing. */
type Find = (value: unknown, at: string) => string | undefined;

const BASIC: Record<string, (value: unknown) => boolean> = {
	unknown: () => true,
	null: (value) => value === null,
	string: (value) => typeof value === "string",
	number: (value) => typeof value === "number",
	boolean: (value) => typeof value === "boolean",
};

export function checker(checks: Checks): Check {
	// Each type is read once.
	const known = new Map<string, Find>();
	const find = (type: string): Find => {
		const ready = known.get(type) ?? read(type, named);
		known.set(type, ready);
		return ready;
	};
	const named = (name: string): Find => {
		const is = BASIC[name];
		if (is) {
			return (value, at) => (is(value) ? undefined : wrong(at, name));
		}
		const type = checks[name] ?? "unknown";
		if (typeof type === "string") {
			return (value, at) => find(type)(value, at);
		}
		const fields = Object.entries(type);
		return (value, at) =>
			isObject(value) ? inside(value, at, fields, find) : wrong(at, name);
	};
	return (value, type) => {
		const problem = find(type)(value, "");
		if (problem !== undefined) {
			throw new UnexpectedReply(
				`the answer is not as documented: ${problem}`,
				value,
			);
		}
	};
}

function inside(
	value: Record<string, unknown>,
	at: string,
	fields: [string, string][],
	find: (type: string) => Find,
): string | undefined {
	for (const [name, type] of fields) {
		const place = at === "" ? name : `${at}.${name}`;
		const field = Object.hasOwn(value, name) ? value[name] : undefined;
		const isOptional = type.startsWith("?");
		// Many APIs send `null` for what is missing.
		const isMissing = field === undefined || (isOptional && field === null);
		const problem = isMissing
			? missing(place, isOptional)
			: find(isOptional ? type.slice(1) : type)(field, place);
		if (problem !== undefined) {
			return problem;
		}
	}
	return undefined;
}

function missing(at: string, isOptional: boolean): string | undefined {
	return isOptional ? undefined : `${at} is missing`;
}

function wrong(at: string, type: string): string {
	return `${at === "" ? "it" : at} is not ${type}`;
}

/** Reads a type, such as `(Item | null)[]` or `Dict<string>`. */
function read(type: string, named: (name: string) => Find): Find {
	const words = type.match(/\[\]|[|()<>]|[^\s|()<>[\]]+/g) ?? [];
	const union = (): Find => {
		const options = [one()];
		while (words[0] === "|") {
			words.shift();
			options.push(one());
		}
		return anyOf(options, type);
	};
	const one = (): Find => {
		const word = words.shift() ?? "unknown";
		let found: Find;
		if (word === "(" || (word === "Dict" && words[0] === "<")) {
			const isDict = word === "Dict" && words.shift() === "<";
			const item = union();
			words.shift();
			found = isDict ? dict(item) : item;
		} else {
			found = named(word);
		}
		while (words[0] === "[]") {
			words.shift();
			found = list(found);
		}
		return found;
	};
	return union();
}

function anyOf(options: Find[], type: string): Find {
	const [only] = options;
	if (only && options.length === 1) {
		return only;
	}
	return (value, at) => {
		const problems = options.map((find) => find(value, at));
		if (problems.includes(undefined)) {
			return undefined;
		}
		// For `Item | null`, what is wrong inside the item says more.
		const isNullable = options.length === 2 && !options[1]?.(null, at);
		return isNullable ? problems[0] : wrong(at, type);
	};
}

function list(item: Find): Find {
	return (value, at) => {
		if (!Array.isArray(value)) {
			return wrong(at, "a list");
		}
		return first(value.entries(), (place) => `${at}[${place}]`, item);
	};
}

function dict(item: Find): Find {
	return (value, at) => {
		if (!isObject(value)) {
			return wrong(at, "an object");
		}
		const place = (name: string | number) =>
			at === "" ? `${name}` : `${at}.${name}`;
		return first(Object.entries(value), place, item);
	};
}

function first(
	all: Iterable<[string | number, unknown]>,
	place: (key: string | number) => string,
	item: Find,
): string | undefined {
	for (const [key, value] of all) {
		const problem = item(value, place(key));
		if (problem !== undefined) {
			return problem;
		}
	}
	return undefined;
}
