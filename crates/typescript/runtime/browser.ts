/** The login of a person with a browser, for a program that runs on their machine (OAuth
 * authorization code with PKCE). It needs Node, Bun or Deno: it is not for a web page. */

import { openPage, waitForCode } from "./callback.js";
import { ApiError } from "./errors.js";
import type { Fetch } from "./exchange.js";
import { variable } from "./settings.js";
import { basic, type Dict, isObject } from "./values.js";

/** Where the document says that a person logs in. The discovery gives the other two. */
export interface Places {
	baseUrl: string;
	authorizationUrl: string;
	tokenUrl: string;
	discoveryUrl: string;
	/** What the names of its environment variables start with. */
	prefix: string;
}

export interface BrowserLoginOptions {
	/** What the API gave to your application. Without it, its environment variable is used. */
	clientId?: string;
	/** Only when the API asks for it. A program that others install cannot keep one. */
	clientSecret?: string;
	/** What the token is for, separated by spaces. */
	scopes?: string;
	/** That of an earlier session. While it serves, there is no need for the browser. */
	refreshToken?: string;
	/** The port of this machine that gets the answer, when the API only accepts one address:
	 * `http://127.0.0.1:PORT/callback`. Any that is free by default. */
	port?: number;
	/** More values for the page, such as `audience`. */
	params?: Dict<string>;
	/** Shows the page in another way than opening the browser. */
	openPage?: (address: string) => unknown;
	/** Another address for the API. */
	baseUrl?: string;
	/** Another `fetch`, for a proxy, a private certificate or a test. */
	fetch?: Fetch;
	/** Stops waiting for the person. */
	signal?: AbortSignal;
}

/** What a person takes at most to say yes, in milliseconds. */
const PATIENCE = 300_000;
/** The longest wait for an answer of the server of tokens. */
const TIMEOUT = 60_000;
/** How long a token serves when the server does not say it, in seconds. */
const LIFE = 300;
/** The last seconds are not used: the token could expire on the way. */
const MARGIN = 30;
const LOCAL = ["localhost", "127.0.0.1", "[::1]"];

/** The token of a person, which is renewed while the server allows it. */
export class BrowserSession {
	readonly #fetch: Fetch;
	readonly #url: URL;
	readonly #id: string;
	readonly #secret: string | undefined;
	#token = "";
	/** By the clock of the wall, because a laptop sleeps. */
	#end = 0;
	#refresh: string | undefined;
	#pending: Promise<string> | undefined;

	constructor(
		fetch: Fetch,
		url: URL,
		id: string,
		secret: string | undefined,
		refresh: string | undefined,
	) {
		this.#fetch = fetch;
		this.#url = url;
		this.#id = id;
		this.#secret = secret;
		this.#refresh = refresh;
	}

	/** The token, or a new one when it has ended. It is the option `token` of a client. */
	readonly token = async (): Promise<string> => {
		if (Date.now() < this.#end) {
			return this.#token;
		}
		this.#pending ??= this.#renew().finally(() => {
			this.#pending = undefined;
		});
		return this.#pending;
	};

	/** To log in again without the browser. Keep it where only the person can read it. It
	 * may change with each new token. */
	get refreshToken(): string | undefined {
		return this.#refresh;
	}

	#renew(): Promise<string> {
		if (!this.#refresh) {
			throw new ApiError("the login has ended: log in again");
		}
		return this.ask({
			grant_type: "refresh_token",
			refresh_token: this.#refresh,
		});
	}

	/** Changes a form for a token. The standard asks servers to take the secret in the header;
	 * some only take it in the body. */
	async ask(form: Record<string, string>): Promise<string> {
		const user = { client_id: this.#id };
		let response: Response;
		if (this.#secret) {
			const authorization = basic(`${this.#id}:${this.#secret}`);
			response = await this.#send(form, { authorization });
			if (response.status >= 400 && response.status < 500) {
				const secret = { client_secret: this.#secret };
				response = await this.#send({ ...form, ...user, ...secret });
			}
		} else {
			response = await this.#send({ ...form, ...user });
		}
		const answer = await read(response);
		const { access_token: token, refresh_token: refresh } = answer;
		if (typeof token !== "string" || token === "") {
			const reason = clean(answer.error ?? "no token");
			throw new ApiError(
				`${this.#url} did not give a token: HTTP ${response.status}, ${reason}`,
			);
		}
		const life = Number(answer.expires_in) || LIFE;
		this.#token = token;
		this.#end = Date.now() + Math.max(life - MARGIN, 1) * 1000;
		// Some servers give the next one only when it changes.
		this.#refresh = typeof refresh === "string" ? refresh : this.#refresh;
		return token;
	}

	#send(form: Record<string, string>, more = {}): Promise<Response> {
		const type = "application/x-www-form-urlencoded";
		return send(this.#fetch, this.#url, {
			method: "POST",
			headers: { "content-type": type, ...more },
			body: new URLSearchParams(form).toString(),
		});
	}
}

/** Opens the page and waits until the person says yes, five minutes at most. */
export async function login(
	places: Places,
	options: BrowserLoginOptions,
): Promise<BrowserSession> {
	const { prefix, discoveryUrl } = places;
	const { port = 0, params = {}, refreshToken } = options;
	const id = options.clientId || variable(`${prefix}_CLIENT_ID`);
	const secret = options.clientSecret || variable(`${prefix}_CLIENT_SECRET`);
	if (!id) {
		throw new TypeError(
			`the login needs clientId, or the variable ${prefix}_CLIENT_ID`,
		);
	}
	const fetch: Fetch =
		options.fetch ?? ((url, init) => globalThis.fetch(url, init));
	const { page, url } = await find(places, options.baseUrl, fetch);
	const session = new BrowserSession(fetch, url, id, secret, refreshToken);
	if (refreshToken) {
		try {
			await session.token();
			return session;
		} catch (error) {
			// An old one that does not serve is not an error: the person logs in again.
			if (!(error instanceof ApiError)) {
				throw error;
			}
		}
	}
	const late = AbortSignal.timeout(PATIENCE);
	const signal = options.signal
		? AbortSignal.any([options.signal, late])
		: late;
	const [state, verifier] = [random(), random()];
	const bytes = new TextEncoder().encode(verifier);
	const challenge = new Uint8Array(
		await crypto.subtle.digest("SHA-256", bytes),
	);
	const show = async (redirect: string): Promise<void> => {
		const scopes = options.scopes || (discoveryUrl ? "openid" : "");
		const values: Dict<string> = {
			response_type: "code",
			client_id: id,
			redirect_uri: redirect,
			state,
			code_challenge: base64(challenge),
			code_challenge_method: "S256",
			...(scopes ? { scope: scopes } : {}),
			...params,
		};
		for (const [name, value] of Object.entries(values)) {
			page.searchParams.set(name, value);
		}
		await (options.openPage ?? openPage)(page.href);
	};
	const { code, redirect } = await waitForCode(port, state, show, signal);
	await session.ask({
		grant_type: "authorization_code",
		code,
		redirect_uri: redirect,
		code_verifier: verifier,
	});
	return session;
}

/** The page for the person and the server of tokens. */
async function find(
	places: Places,
	baseUrl: string | undefined,
	fetch: Fetch,
): Promise<{ page: URL; url: URL }> {
	const base = baseUrl || places.baseUrl;
	let { authorizationUrl: page, tokenUrl: token } = places;
	if (places.discoveryUrl !== "") {
		const url = safe(places.discoveryUrl, base);
		const found = await read(await send(fetch, url, {}));
		page = String(found.authorization_endpoint ?? "");
		token = String(found.token_endpoint ?? "");
		if (page === "" || token === "") {
			throw new ApiError(`${url} does not say where a person logs in`);
		}
	}
	return { page: safe(page, base), url: safe(token, base) };
}

/** A code or a secret never travels in the clear. */
function safe(text: string, base: string): URL {
	const url = base ? new URL(text, base) : new URL(text);
	const isLocal = url.protocol === "http:" && LOCAL.includes(url.hostname);
	if (url.protocol !== "https:" && !isLocal) {
		throw new TypeError(`${url}: a login is only done over https`);
	}
	return url;
}

async function send(
	fetch: Fetch,
	url: URL,
	init: RequestInit,
): Promise<Response> {
	try {
		return await fetch(url.href, {
			...init,
			headers: { accept: "application/json", ...init.headers },
			// A code or a secret never follows a redirect to another host.
			redirect: "manual",
			signal: AbortSignal.timeout(TIMEOUT),
		});
	} catch (error) {
		const reason = error instanceof Error ? error.message : String(error);
		throw new ApiError(`the login cannot reach ${url.host}: ${reason}`);
	}
}

async function read(response: Response): Promise<Dict<unknown>> {
	try {
		const answer: unknown = await response.json();
		return isObject(answer) ? answer : {};
	} catch {
		return {};
	}
}

/** Without what could change a terminal. */
function clean(text: unknown): string {
	return String(text).replace(/\p{Cc}/gu, " ");
}

function random(): string {
	return base64(crypto.getRandomValues(new Uint8Array(32)));
}

function base64(data: Uint8Array): string {
	const text = btoa(String.fromCharCode(...data));
	return text.replace(/=+$/, "").replaceAll("+", "-").replaceAll("/", "_");
}
