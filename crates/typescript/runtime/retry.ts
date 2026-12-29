/** When a call is tried again, and after how long. */

import type { Call } from "./request.js";
import type { Dict } from "./values.js";

const REPEATABLE = ["GET", "HEAD", "OPTIONS", "PUT", "DELETE"];
const KEYED = ["POST", "PATCH"];
const TEMPORARY = [408, 429, 500, 502, 503, 504];
/** In seconds. */
const LONGEST_WAIT = 60;

/** The call with its key, which has to be the same in every attempt. `general` is the
 * header of the client, for the calls that create or change something. */
export function keyed(
	call: Call,
	general: string | undefined,
	given: Dict<string> = {},
): Call {
	const key = call.key ?? (KEYED.includes(call.method) ? general : undefined);
	if (key === undefined) {
		return call;
	}
	const isKey = ([name, value]: [string, unknown]): boolean =>
		name.toLowerCase() === key.toLowerCase() && value !== undefined;
	const all = [...Object.entries(call.headers ?? {}), ...Object.entries(given)];
	return all.some(isKey)
		? { ...call, key }
		: { ...call, key, headers: { ...call.headers, [key]: random() } };
}

/** `crypto.randomUUID` does not exist in a page without HTTPS. */
function random(): string {
	const bytes = crypto.getRandomValues(new Uint8Array(16));
	return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0"))
		.join("")
		.replace(/^(.{8})(.{4}).(.{3}).(.{3})(.{12})$/, "$1-$2-4$3-a$4-$5");
}

/** Milliseconds before trying again, or `undefined` to give up. Without a response,
 * the API was not reached. */
export function waitBefore(
	call: Call,
	attempt: number,
	response: Response | undefined,
): number | undefined {
	const isSafe = REPEATABLE.includes(call.method) || call.key !== undefined;
	if (!isSafe && response?.status !== 429) {
		return undefined;
	}
	if (response && !TEMPORARY.includes(response.status)) {
		return undefined;
	}
	const text = response?.headers.get("retry-after") ?? "";
	const asked = text.trim() === "" ? Number.NaN : Number(text);
	if (Number.isNaN(asked)) {
		return backoff(attempt);
	}
	return asked <= LONGEST_WAIT ? asked * 1000 : undefined;
}

export async function sleep(
	milliseconds: number,
	signal: AbortSignal | undefined,
): Promise<void> {
	signal?.throwIfAborted();
	await new Promise<void>((resolve, reject) => {
		const stop = (): void => {
			clearTimeout(timer);
			reject(signal?.reason);
		};
		const timer = setTimeout(() => {
			signal?.removeEventListener("abort", stop);
			resolve();
		}, milliseconds);
		signal?.addEventListener("abort", stop, { once: true });
	});
}

function backoff(attempt: number): number {
	return Math.min(500 * 2 ** attempt, 8000) * (0.75 + Math.random() / 2);
}
