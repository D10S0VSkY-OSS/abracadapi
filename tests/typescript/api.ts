/** An API in memory. */

type Handler = (request: Request) => Response | Promise<Response>;

/** A `fetch` that asks `handler`, and what it was asked. */
export function api(handler: Handler): {
	fetch: (url: string, init: RequestInit) => Promise<Response>;
	calls: Request[];
} {
	const calls: Request[] = [];
	return {
		calls,
		fetch: async (url, init) => {
			const request = new Request(url, init);
			calls.push(request.clone() as Request);
			return handler(request);
		},
	};
}

export function reply(
	body: unknown,
	status = 200,
	headers: Record<string, string> = {},
): Response {
	return new Response(JSON.stringify(body), { status, headers });
}

export async function collect<T>(all: AsyncIterable<T>): Promise<T[]> {
	const found: T[] = [];
	for await (const one of all) {
		found.push(one);
	}
	return found;
}
