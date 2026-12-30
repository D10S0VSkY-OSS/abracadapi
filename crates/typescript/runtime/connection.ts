/** What every operation uses to call the API. */

import { ApiError, ConnectionFailed, UnexpectedReply } from "./errors.js";
import { events } from "./events.js";
import {
	type Answer,
	exchange,
	type Failure,
	type Fetch,
	hide,
	type Read,
} from "./exchange.js";
import type { Grant } from "./oauth.js";
import { nextLink, Page } from "./pages.js";
import { type Call, type Prepared, prepare, type Secret } from "./request.js";
import { keyed, sleep, waitBefore } from "./retry.js";
import {
	type CallOptions,
	type Check,
	type Credential,
	grantOf,
	type Settings,
	type Sign,
	variable,
} from "./settings.js";
import { type Dict, isObject, parse } from "./values.js";

export class Connection {
	readonly #baseUrl: string;
	readonly #credentials: Credential[];
	readonly #grant: Grant | undefined;
	readonly #timeout: number;
	readonly #maxRetries: number;
	readonly #headers: Dict<string>;
	readonly #idempotencyHeader: string | undefined;
	readonly #fetch: Fetch;
	readonly #sign: Sign | undefined;
	readonly #check: Check | undefined;

	constructor(settings: Settings) {
		this.#baseUrl = new URL(settings.baseUrl).href.replace(/\/+$/, "");
		this.#credentials = settings.credentials.map((one) => ({
			...one,
			secret: one.secret || variable(one.variable),
		}));
		this.#grant = this.#credentials[0]?.secret
			? undefined
			: grantOf(this.#baseUrl, settings.oauth);
		this.#timeout = settings.timeout ?? 60_000;
		this.#maxRetries = settings.maxRetries ?? 2;
		this.#headers = settings.headers ?? {};
		this.#idempotencyHeader = settings.idempotencyHeader;
		this.#sign = settings.sign;
		this.#check = settings.check;
		this.#fetch = settings.fetch ?? ((url, init) => fetch(url, init));
	}

	async json<T>(options: CallOptions, call: Call): Promise<T> {
		const { value } = await this.#send(options, call, asText);
		return this.#checked(call, parse(value)) as T;
	}

	#checked(call: Call, value: unknown): unknown {
		if (call.returns !== undefined) {
			this.#check?.(value, call.returns);
		}
		return value;
	}

	async nothing(options: CallOptions, call: Call): Promise<void> {
		await this.#send(options, call, asBytes);
	}

	async text(options: CallOptions, call: Call): Promise<string> {
		return (await this.#send(options, call, asText)).value;
	}

	async bytes(
		options: CallOptions,
		call: Call,
	): Promise<Uint8Array<ArrayBuffer>> {
		return (await this.#send(options, call, asBytes)).value;
	}

	async events<T>(
		options: CallOptions,
		call: Call,
	): Promise<AsyncGenerator<T, void>> {
		const headers = { ...call.headers, accept: "text/event-stream" };
		const read = async (response: Response) =>
			response.body ?? new Blob().stream();
		const { value } = await this.#send(options, { ...call, headers }, read);
		return this.#events(value, call, options.signal);
	}

	/** Pages that the `Link` header joins, only inside the same origin. */
	async linked<T>(options: CallOptions, call: Call): Promise<Page<T>> {
		const { response, url, value } = await this.#send(options, call, asText);
		const items = listOf<T>(this.#checked(call, parse(value)));
		const link = nextLink(response.headers);
		if (link === undefined || !URL.canParse(link, url)) {
			return new Page(items);
		}
		const next = new URL(link, url);
		return next.origin === url.origin
			? new Page(items, () =>
					this.linked(options, { ...call, query: {}, url: next }),
				)
			: new Page(items);
	}

	/** `{"data": [...], "has_more": true}`: the next page starts after the last id. */
	async cursor<T>(
		parameter: string,
		options: CallOptions,
		call: Call,
	): Promise<Page<T>> {
		const { value } = await this.#send(options, call, asText);
		const page = parse(value);
		const { data, has_more: hasMore } = isObject(page) ? page : {};
		const items = listOf<T>(this.#checked(call, data));
		const last: unknown = items.at(-1);
		// Without an id, the next page would be this one again.
		if (!hasMore || !isObject(last) || last.id === undefined) {
			return new Page(items);
		}
		const query = {
			...call.query,
			ending_before: undefined,
			[parameter]: last.id,
		};
		return new Page(items, () =>
			this.cursor(parameter, options, { ...call, query }),
		);
	}

	async #send<T>(
		options: CallOptions,
		first: Call,
		read: Read<T>,
	): Promise<Answer<T>> {
		const call = keyed(first, this.#idempotencyHeader, options.headers);
		for (let attempt = 0; ; attempt += 1) {
			const answer = await this.#renewing(options, call, read);
			if (!("error" in answer)) {
				options.onResponse?.(answer.response);
				return answer;
			}
			const wait = waitBefore(call, attempt, answer.response);
			if (wait === undefined || attempt >= this.#maxRetries) {
				if (answer.response) {
					options.onResponse?.(answer.response);
				}
				throw answer.error;
			}
			await sleep(wait, options.signal);
		}
	}

	/** The API may forget a token before the time that it said: then it is asked for
	 * again, once. */
	async #renewing<T>(
		options: CallOptions,
		call: Call,
		read: Read<T>,
	): Promise<Answer<T> | Failure> {
		const secrets = await this.#secrets();
		const answer = await this.#try(options, call, read, secrets);
		const [first] = secrets;
		if (answer.response?.status !== 401 || !this.#grant || !first) {
			return answer;
		}
		this.#grant.forget(first.value);
		return this.#try(options, call, read, await this.#secrets());
	}

	async #try<T>(
		options: CallOptions,
		call: Call,
		read: Read<T>,
		secrets: Secret[],
	): Promise<Answer<T> | Failure> {
		const headers = new Headers({ accept: "application/json, */*;q=0.5" });
		const more = { ...this.#headers, ...options.headers };
		for (const [name, value] of Object.entries(more)) {
			headers.set(name, value);
		}
		const request = await this.#signed(
			prepare(this.#baseUrl, call, headers, secrets),
			secrets,
		);
		const { timeout = this.#timeout, signal } = options;
		const answer = await exchange(
			this.#fetch,
			request,
			{ timeout, signal },
			read,
		);
		if ("error" in answer && !answer.response) {
			return {
				error: new ConnectionFailed(hide(answer.error.message, secrets)),
			};
		}
		return answer;
	}

	async #signed(request: Prepared, secrets: Secret[]): Promise<Prepared> {
		const isKey = ({ place }: { place: string }) => place === "aws";
		const service = this.#credentials.find(isKey)?.name;
		return this.#sign && service !== undefined
			? this.#sign(request, service, secrets.find(isKey)?.value)
			: request;
	}

	/** The secrets of the moment, all those that the client has. */
	async #secrets(): Promise<Secret[]> {
		const secrets: Secret[] = [];
		if (this.#grant) {
			const limits = { timeout: this.#timeout, signal: undefined };
			const value = await this.#grant.token((request) =>
				exchange(this.#fetch, request, limits, asText),
			);
			secrets.push({ place: "bearer", name: "", value });
		}
		for (const { place, name, secret } of this.#credentials) {
			const value = typeof secret === "function" ? await secret() : secret;
			if (value) {
				secrets.push({ place, name, value });
			}
		}
		return secrets;
	}

	async *#events<T>(
		stream: ReadableStream<Uint8Array>,
		call: Call,
		signal: AbortSignal | undefined,
	): AsyncGenerator<T, void> {
		try {
			for await (const text of events(stream)) {
				yield this.#checked(call, parse(text)) as T;
			}
		} catch (error) {
			signal?.throwIfAborted();
			throw error instanceof ApiError
				? error
				: new ConnectionFailed("the events stopped before their end");
		}
	}
}

async function asText(response: Response): Promise<string> {
	return response.text();
}

async function asBytes(response: Response): Promise<Uint8Array<ArrayBuffer>> {
	return new Uint8Array(await response.arrayBuffer());
}

function listOf<T>(value: unknown): T[] {
	if (!Array.isArray(value)) {
		throw new UnexpectedReply("the answer is not a list", value);
	}
	return value;
}
