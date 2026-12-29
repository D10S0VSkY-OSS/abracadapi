/** What can go wrong in a call. */

/** The base of every error of this package. */
export class ApiError extends Error {
	override name = "ApiError";
}

/** The API could not be reached, or did not answer in time. */
export class ConnectionFailed extends ApiError {
	override name = "ConnectionFailed";
}

/** The API answered something that its document does not describe. */
export class UnexpectedReply extends ApiError {
	override name = "UnexpectedReply";
	/** What it answered. */
	readonly body: unknown;

	constructor(message: string, body: unknown) {
		super(message);
		this.body = body;
	}
}

/** The API answered with an error status. */
export class StatusError extends ApiError {
	override name = "StatusError";
	readonly status: number;
	readonly headers: Headers;
	/** The answer: its JSON, or its text when it is not JSON. */
	readonly body: unknown;

	constructor(response: Response, text: string) {
		super(`HTTP ${response.status}: ${text.slice(0, 500)}`);
		this.status = response.status;
		this.headers = response.headers;
		this.body = read(text);
	}
}

/** 400 or 422: the values of the call are not valid. */
export class BadRequest extends StatusError {
	override name = "BadRequest";
}

/** 401: the credential is missing or not valid. */
export class NotAuthenticated extends StatusError {
	override name = "NotAuthenticated";
}

/** 403: the credential does not give access. */
export class NotAllowed extends StatusError {
	override name = "NotAllowed";
}

/** 404 */
export class NotFound extends StatusError {
	override name = "NotFound";
}

/** 409 */
export class Conflict extends StatusError {
	override name = "Conflict";
}

/** 429, after the retries. */
export class TooManyRequests extends StatusError {
	override name = "TooManyRequests";
}

/** 500 or higher. */
export class ServerError extends StatusError {
	override name = "ServerError";
}

const BY_STATUS = new Map([
	[400, BadRequest],
	[401, NotAuthenticated],
	[403, NotAllowed],
	[404, NotFound],
	[409, Conflict],
	[422, BadRequest],
	[429, TooManyRequests],
]);

/** The error of a status. */
export function errorOf(response: Response, text: string): StatusError {
	const fallback = response.status >= 500 ? ServerError : StatusError;
	const Kind = BY_STATUS.get(response.status) ?? fallback;
	return new Kind(response, text);
}

function read(text: string): unknown {
	try {
		return JSON.parse(text);
	} catch {
		return text;
	}
}
