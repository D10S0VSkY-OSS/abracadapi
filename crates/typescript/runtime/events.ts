/** Server-sent events. */

/** The data of each event of a stream. */
export async function* events(
	stream: ReadableStream<Uint8Array>,
): AsyncGenerator<string, void> {
	let data: string[] = [];
	for await (const line of lines(stream)) {
		if (line.startsWith("data:")) {
			data.push(line.slice(5).replace(/^ /, ""));
		}
		if (line === "") {
			const text = data.join("\n");
			data = [];
			// Several APIs close the stream with this word instead of an event.
			if (text !== "" && text !== "[DONE]") {
				yield text;
			}
		}
	}
}

async function* lines(
	stream: ReadableStream<Uint8Array>,
): AsyncGenerator<string, void> {
	const reader = stream.getReader();
	const decoder = new TextDecoder();
	let rest = "";
	try {
		let part = await reader.read();
		while (!part.done) {
			// A `\r` at the end waits: its `\n` may come in the next part.
			const text = rest + decoder.decode(part.value, { stream: true });
			const complete = text.split(/\r\n|\n|\r(?!$)/);
			rest = complete.pop() ?? "";
			yield* complete;
			part = await reader.read();
		}
		yield* (rest + decoder.decode()).split(/\r\n?/);
	} finally {
		// Whoever stops reading also closes the connection.
		await reader.cancel().catch(() => undefined);
	}
}
