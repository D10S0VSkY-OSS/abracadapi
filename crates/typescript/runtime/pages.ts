/** Lists that come in pages. */

/** One page. `for await` goes on through the next ones. */
export class Page<T> implements AsyncIterable<T> {
	/** The items of this page only. */
	readonly items: T[];
	readonly #next: (() => Promise<Page<T>>) | undefined;

	constructor(items: T[], next?: () => Promise<Page<T>>) {
		this.items = items;
		this.#next = next;
	}

	get hasNext(): boolean {
		return this.#next !== undefined;
	}

	async nextPage(): Promise<Page<T> | undefined> {
		return this.#next?.();
	}

	async *[Symbol.asyncIterator](): AsyncGenerator<T, void> {
		let page: Page<T> | undefined = this;
		while (page) {
			yield* page.items;
			page = await page.nextPage();
		}
	}
}

/** The address with `rel="next"` in a `Link` header. */
export function nextLink(headers: Headers): string | undefined {
	for (const link of (headers.get("link") ?? "").split(/,(?=\s*<)/)) {
		const [, url, rest = ""] = /^\s*<([^>]*)>(.*)$/.exec(link) ?? [];
		const rel = /;\s*rel\s*=\s*"?([^";]*)/i.exec(rest)?.[1] ?? "";
		if (rel.toLowerCase().split(/\s+/).includes("next")) {
			return url;
		}
	}
	return undefined;
}
