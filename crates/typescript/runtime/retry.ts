/** When a call is tried again, and after how long. */

const REPEATABLE = ["GET", "HEAD", "OPTIONS", "PUT", "DELETE"];
const TEMPORARY = [408, 429, 500, 502, 503, 504];
/** In seconds. */
const LONGEST_WAIT = 60;

/** Milliseconds before trying again, or `undefined` to give up. Without a response,
 * the API was not reached. */
export function waitBefore(
	method: string,
	attempt: number,
	response: Response | undefined,
): number | undefined {
	if (!REPEATABLE.includes(method) && response?.status !== 429) {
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
