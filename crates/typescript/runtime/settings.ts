/** What a client is told once. */

import type { Fetch } from "./exchange.js";
import { Grant } from "./oauth.js";
import type { Prepared, Secret } from "./request.js";
import type { Dict } from "./values.js";

/** Options of one call. */
export interface CallOptions {
	/** Stops the call. */
	signal?: AbortSignal;
	/** Milliseconds to wait for the answer, instead of those of the client. */
	timeout?: number;
	/** More headers. */
	headers?: Dict<string>;
	/** Receives the last response of each call, also of those that end in an error, to
	 * read its status and its headers. Its content is already read. */
	onResponse?: (response: Response) => void;
}

/** A token, or a function that gives a fresh one for each call. */
export type Token = string | (() => string | Promise<string>);

export interface Credential {
	place: Secret["place"];
	/** The name that it has there. */
	name: string;
	/** The environment variable that has it when the person does not give it. */
	variable: string;
	secret: Token | undefined;
}

interface OAuth {
	/** It may be relative to the address of the API. */
	tokenUrl: string;
	scopes: string | undefined;
	clientId: string | undefined;
	clientSecret: string | undefined;
	/** What the names of its environment variables start with. */
	prefix: string;
}

/** Signs a request for a service of AWS. */
export type Sign = (
	request: Prepared,
	service: string,
	secret: string | undefined,
) => Promise<Prepared>;

/** Throws when a value is not of a type. */
export type Check = (value: unknown, type: string) => void;

export interface Settings {
	baseUrl: string;
	/** The first is the one that OAuth gives. */
	credentials: Credential[];
	oauth?: OAuth;
	sign?: Sign;
	check?: Check;
	timeout: number | undefined;
	maxRetries: number | undefined;
	headers: Dict<string> | undefined;
	idempotencyHeader: string | undefined;
	fetch: Fetch | undefined;
}

/** The value of an environment variable, where there are variables. */
export function variable(name: string): string | undefined {
	const { process } = globalThis as {
		process?: { env?: Dict<string | undefined> };
	};
	try {
		return process?.env?.[name];
	} catch {
		// Deno asks for a permission to read them.
		return undefined;
	}
}

/** What changes the identifier and the secret for a token, when both are known. */
export function grantOf(
	baseUrl: string,
	oauth: OAuth | undefined,
): Grant | undefined {
	if (!oauth) {
		return undefined;
	}
	const id = oauth.clientId || variable(`${oauth.prefix}_CLIENT_ID`);
	const secret =
		oauth.clientSecret || variable(`${oauth.prefix}_CLIENT_SECRET`);
	return id && secret
		? new Grant(
				new URL(oauth.tokenUrl, baseUrl),
				id,
				secret,
				oauth.scopes ?? "",
			)
		: undefined;
}
