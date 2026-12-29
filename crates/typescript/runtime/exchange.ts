/** Sends a request and reads its answer, within a time. */

import {
	ApiError,
	ConnectionFailed,
	errorOf,
	UnexpectedReply,
} from "./errors.js";
import type { Prepared, Secret } from "./request.js";

/** What `fetch` does, to use another one. */
export type Fetch = (url: string, init: RequestInit) => Promise<Response>;

/** Reads the content of a good answer. */
export type Read<T> = (response: Response) => Promise<T>;

export interface Answer<T> {
	response: Response;
	/** The address that answered, after the redirects. */
	url: URL;
	value: T;
}

/** An error, and the response when there was one. */
export interface Failure {
	error: ApiError;
	response?: Response;
	/** Its content. */
	text?: string;
}

export interface Limits {
	/** In milliseconds. */
	timeout: number;
	signal: AbortSignal | undefined;
}

const MAX_REDIRECTS = 5;
const REDIRECTS = [301, 302, 303, 307, 308];
/** `setTimeout` takes a longer time as none. */
const LONGEST_TIMEOUT = 2 ** 31 - 1;

export async function exchange<T>(
	fetch: Fetch,
	request: Prepared,
	limits: Limits,
	read: Read<T>,
): Promise<Answer<T> | Failure> {
	const { timeout, signal } = limits;
	signal?.throwIfAborted();
	const late = new AbortController();
	const timer = setTimeout(
		() => late.abort(),
		Math.min(timeout, LONGEST_TIMEOUT),
	);
	const any = signal ? AbortSignal.any([signal, late.signal]) : late.signal;
	try {
		const { response, url } = await follow(fetch, request, any);
		if (!response.ok) {
			const text = await response.text();
			return { response, text, error: errorOf(response, text) };
		}
		return { response, url, value: await read(response) };
	} catch (error) {
		signal?.throwIfAborted();
		if (error instanceof ApiError) {
			throw error;
		}
		const text = late.signal.aborted
			? `no answer in ${timeout} ms`
			: reason(error);
		return { error: new ConnectionFailed(text) };
	} finally {
		clearTimeout(timer);
	}
}

/** What went wrong, without the error itself: it may have the whole address. */
export function reason(error: unknown): string {
	if (!(error instanceof Error)) {
		return String(error);
	}
	const { message, cause } = error;
	return cause instanceof Error ? `${message}: ${cause.message}` : message;
}

/** Some platforms put the address in the message, and it may carry a secret. */
export function hide(text: string, secrets: Secret[]): string {
	return secrets
		.flatMap(({ value }) => [
			value,
			encodeURIComponent(value),
			new URLSearchParams([["", value]]).toString().slice(1),
		])
		.reduce((clean, secret) => clean.replaceAll(secret, "***"), text);
}

async function follow(
	fetch: Fetch,
	first: Prepared,
	signal: AbortSignal,
): Promise<{ response: Response; url: URL }> {
	let request = first;
	for (let count = 0; ; count += 1) {
		const { url, init } = request;
		const response = await fetch(url.href, {
			...init,
			signal,
			redirect: "manual",
		});
		if (response.type === "opaqueredirect") {
			throw new UnexpectedReply(
				"the API redirects, and a browser does not say where: use its final address",
				null,
			);
		}
		const next =
			count < MAX_REDIRECTS ? redirected(response, request) : undefined;
		if (next === undefined) {
			return { response, url };
		}
		await response.body?.cancel();
		request = next;
	}
}

/** The next request of a redirect, only inside the same origin: the credential must
 * not reach another host. */
function redirected(
	response: Response,
	{ url, init }: Prepared,
): Prepared | undefined {
	const location = response.headers.get("location") ?? "";
	const isRedirect = REDIRECTS.includes(response.status) && location !== "";
	if (!isRedirect || !URL.canParse(location, url)) {
		return undefined;
	}
	const target = new URL(location, url);
	if (target.origin !== url.origin) {
		return undefined;
	}
	if (!becomesGet(response.status, init.method ?? "GET")) {
		return { url: target, init };
	}
	const headers = new Headers(init.headers);
	headers.delete("content-type");
	return { url: target, init: { ...init, method: "GET", headers, body: null } };
}

function becomesGet(status: number, method: string): boolean {
	const isSeen = status === 302 || status === 303;
	return (isSeen && method !== "HEAD") || (status === 301 && method === "POST");
}
