/** Waits on this machine for the answer that a browser brings, and opens the browser. */

import { ApiError } from "./errors.js";

/** What is used of `node:http`: this package does not depend on the types of Node. */
interface Http {
	createServer(
		answer: (request: { url?: string }, response: Reply) => void,
	): Server;
}

interface Reply {
	writeHead(status: number, headers: Record<string, string>): void;
	end(text: string): void;
}

interface Server {
	listen(port: number, host: string, ready: () => void): void;
	on(event: "error", listener: (error: Error) => void): void;
	address(): { port: number };
	close(): void;
}

/** And of `node:child_process`. */
interface Processes {
	spawn(
		command: string,
		words: string[],
		options: { stdio: "ignore"; detached: boolean },
	): {
		on(event: "error" | "spawn", listener: () => void): void;
		unref(): void;
	};
}

/** The code, and the address where it came. `show` gets that address when it is ready. */
export async function waitForCode(
	port: number,
	state: string,
	show: (redirect: string) => Promise<void>,
	signal: AbortSignal,
): Promise<{ code: string; redirect: string }> {
	const { createServer } = await load<Http>("node:http");
	let finish: (given: URLSearchParams) => void = () => {};
	let fail: (error: unknown) => void = () => {};
	const answer = new Promise<URLSearchParams>((resolve, reject) => {
		finish = resolve;
		fail = reject;
	});
	const server = createServer(({ url }, response) => {
		const { pathname, searchParams: given } = parse(url);
		// Other pages may call this port too, and they do not know the state.
		if (pathname !== "/callback" || given.get("state") !== state) {
			reply(response, 404, "This page is only for a login.");
			return;
		}
		const done = given.has("code");
		reply(
			response,
			200,
			done ? "Done. You can close this page." : "The login did not finish.",
		);
		finish(given);
	});
	const late = () => fail(new ApiError("nobody finished the login"));
	signal.addEventListener("abort", late);
	try {
		signal.throwIfAborted();
		server.on("error", ({ message }) => {
			fail(new ApiError(`the login cannot use the port: ${message}`));
		});
		let redirect = "";
		server.listen(port, "127.0.0.1", () => {
			redirect = `http://127.0.0.1:${server.address().port}/callback`;
			show(redirect).catch(fail);
		});
		const given = await answer;
		const code = given.get("code");
		if (!code) {
			const reason = given.get("error_description") ?? given.get("error") ?? "";
			const text = reason.replace(/\p{Cc}/gu, " ");
			throw new ApiError(`the login was refused: ${text}`);
		}
		return { code, redirect };
	} finally {
		signal.removeEventListener("abort", late);
		server.close();
	}
}

/** Opens a page in the browser of the person. */
export async function openPage(address: string): Promise<void> {
	const { spawn } = await load<Processes>("node:child_process");
	const { process } = globalThis as { process?: { platform?: string } };
	const [command, ...words] = {
		darwin: ["open"],
		win32: ["rundll32", "url.dll,FileProtocolHandler"],
	}[process?.platform ?? ""] ?? ["xdg-open"];
	await new Promise<void>((resolve, reject) => {
		const child = spawn(command ?? "", [...words, address], {
			stdio: "ignore",
			detached: true,
		});
		child.on("spawn", resolve);
		child.on("error", () => {
			const help = "there is no browser here: show the page with `openPage`";
			reject(new ApiError(help));
		});
		child.unref();
	});
}

/** By a name that is not written in the import, so that no tool looks for its types or puts it
 * in a web page. */
async function load<T>(name: string): Promise<T> {
	return (await import(name)) as T;
}

function parse(path = ""): URL {
	const base = "http://127.0.0.1";
	return new URL(URL.canParse(path, base) ? path : "/", base);
}

function reply(response: Reply, status: number, text: string): void {
	response.writeHead(status, {
		"content-type": "text/plain",
		connection: "close",
	});
	response.end(text);
}
