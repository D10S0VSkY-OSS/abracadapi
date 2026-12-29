/** Changes an identifier and a secret for a token (OAuth client credentials). */

import { NotAuthenticated, UnexpectedReply } from "./errors.js";
import type { Answer, Failure } from "./exchange.js";
import type { Prepared } from "./request.js";
import { basic, isObject, parse } from "./values.js";

/** Sends a request that carries a secret. */
type Send = (request: Prepared) => Promise<Answer<string> | Failure>;

/** How long a token serves when the server does not say it, in seconds. */
const LIFE = 300;
/** The last seconds are not used: the token could expire on the way. */
const MARGIN = 30;
const LOCAL = ["localhost", "127.0.0.1", "[::1]"];

export class Grant {
	readonly #url: URL;
	readonly #clientId: string;
	readonly #clientSecret: string;
	readonly #scopes: string;
	#token = "";
	#end = 0;
	#pending: Promise<string> | undefined;

	constructor(
		url: URL,
		clientId: string,
		clientSecret: string,
		scopes: string,
	) {
		if (url.protocol !== "https:" && !LOCAL.includes(url.hostname)) {
			throw new TypeError(`${url}: a secret is only sent over https`);
		}
		this.#url = url;
		this.#clientId = clientId;
		this.#clientSecret = clientSecret;
		this.#scopes = scopes;
	}

	/** The token in use, or a new one. Calls at the same time share the request. */
	async token(send: Send): Promise<string> {
		if (this.#token !== "" && performance.now() < this.#end) {
			return this.#token;
		}
		this.#pending ??= this.#ask(send).finally(() => {
			this.#pending = undefined;
		});
		return this.#pending;
	}

	/** Leaves a token that the API refused, unless there is a newer one. */
	forget(token: string): void {
		if (this.#token === token) {
			this.#token = "";
		}
	}

	/** The standard asks servers to take the secret in the header; some only take it
	 * in the body. */
	async #ask(send: Send): Promise<string> {
		let answer = await send(this.#request(false));
		const status = answer.response?.status ?? 0;
		if (status >= 400 && status < 500) {
			answer = await send(this.#request(true));
		}
		if ("error" in answer) {
			throw answer.response
				? new NotAuthenticated(answer.response, answer.text ?? "")
				: answer.error;
		}
		return this.#save(answer.value);
	}

	#request(inBody: boolean): Prepared {
		const form = new URLSearchParams({ grant_type: "client_credentials" });
		if (this.#scopes !== "") {
			form.set("scope", this.#scopes);
		}
		const headers = new Headers({
			accept: "application/json",
			"content-type": "application/x-www-form-urlencoded",
		});
		if (inBody) {
			form.set("client_id", this.#clientId);
			form.set("client_secret", this.#clientSecret);
		} else {
			headers.set(
				"authorization",
				basic(`${this.#clientId}:${this.#clientSecret}`),
			);
		}
		const init = { method: "POST", headers, body: form.toString() };
		return { url: this.#url, init };
	}

	#save(text: string): string {
		const answer = parse(text);
		const { access_token: token, expires_in: seconds } = isObject(answer)
			? answer
			: {};
		if (typeof token !== "string" || token === "") {
			throw new UnexpectedReply("the server of tokens did not give one", null);
		}
		const life = Number(seconds) || LIFE;
		this.#token = token;
		this.#end = performance.now() + Math.max(life - MARGIN, 1) * 1000;
		return token;
	}
}
