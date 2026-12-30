/** An API where a person logs in with a browser, and with groups inside groups. */

import { expect, test } from "bun:test";
import { ApiError, Club } from "../../target/typescript/club/src/index.js";
import {
	type BrowserLoginOptions,
	browserLogin,
} from "../../target/typescript/club/src/login.js";
import { login } from "../../target/typescript/club/src/runtime/browser.js";
import { api, reply } from "./api.js";

/** Opens the page and answers it, as a browser would. */
function person(given: Record<string, string> = { code: "yes" }) {
	const seen = { page: new URL("http://none"), texts: [] as string[] };
	const visit = async (query: Record<string, string>) => {
		const url = seen.page.searchParams.get("redirect_uri");
		const response = await fetch(`${url}?${new URLSearchParams(query)}`);
		seen.texts.push(`${response.status} ${await response.text()}`);
	};
	const openPage = async (address: string) => {
		seen.page = new URL(address);
		// A page that guesses the port does not know the state.
		await visit({ code: "evil", state: "guess" });
		const state = seen.page.searchParams.get("state") ?? "";
		await visit({ ...given, state });
	};
	return { seen, openPage };
}

/** The API and its server of tokens. */
function server(...tokens: Response[]) {
	return api((request) =>
		new URL(request.url).pathname === "/token"
			? (tokens.shift() ?? reply({}, 500))
			: reply([]),
	);
}

const token = (name: string, more = {}) =>
	reply({ access_token: name, expires_in: "3600", ...more });

async function form(request: Request | undefined) {
	return Object.fromEntries(new URLSearchParams(await request?.text()));
}

test("a person logs in and the token is renewed", async () => {
	const { seen, openPage } = person();
	const { fetch, calls } = server(
		token("one", { expires_in: 1, refresh_token: "again" }),
		token("two"),
	);
	const session = await browserLogin({
		clientId: "me",
		scopes: "read",
		params: { audience: "x" },
		openPage,
		fetch,
	});
	expect(seen.page.href).toStartWith(
		"https://club.test/authorize?theme=dark&response_type=code&client_id=me&",
	);
	expect(seen.page.searchParams.get("scope")).toBe("read");
	expect(seen.page.searchParams.get("audience")).toBe("x");
	expect(seen.texts[0]).toStartWith("404");
	const first = await form(calls[0]);
	expect(first).toMatchObject({ code: "yes", client_id: "me" });
	expect(first.code_verifier?.length).toBe(43);

	// The first token ends in a second.
	await Bun.sleep(1010);
	expect(seen.texts[1]).toBe("200 Done. You can close this page.");
	const client = new Club({ token: session.token, fetch });
	await Promise.all([
		client.chat.completions.list(),
		client.chat.completions.list(),
	]);
	expect(await form(calls[1])).toEqual({
		grant_type: "refresh_token",
		refresh_token: "again",
		client_id: "me",
	});
	expect(calls[2]?.headers.get("authorization")).toBe("Bearer two");
	expect(calls.length).toBe(4);
	expect(session.refreshToken).toBe("again");
});

test("an earlier session needs no browser", async () => {
	const { fetch, calls } = server(
		reply({}, 401),
		token("two", { refresh_token: "next" }),
	);
	const session = await browserLogin({
		clientId: "me",
		clientSecret: "mine",
		refreshToken: "old",
		openPage: () => expect.unreachable(),
		fetch,
	});
	expect(await session.token()).toBe("two");
	expect(session.refreshToken).toBe("next");
	// First in the header, and then in the body.
	expect(calls[0]?.headers.get("authorization")).toStartWith("Basic ");
	expect(await form(calls[1])).toMatchObject({ client_secret: "mine" });
});

test("the person may say no, or nothing", async () => {
	const { openPage } = person({ error: "no", error_description: "not today" });
	const no = browserLogin({ clientId: "me", openPage });
	await expect(no).rejects.toThrow("refused: not today");
	const signal = AbortSignal.timeout(20);
	const nothing = browserLogin({ clientId: "me", openPage: () => {}, signal });
	await expect(nothing).rejects.toThrow(ApiError);
});

test("a login is not done in the clear", async () => {
	const options: BrowserLoginOptions = {
		clientId: "me",
		baseUrl: "http://club.test",
	};
	await expect(browserLogin(options)).rejects.toThrow("only done over https");
	await expect(browserLogin()).rejects.toThrow("CLUB_CLIENT_ID");
});

test("the places may be in another document", async () => {
	const { seen, openPage } = person();
	const found = {
		authorization_endpoint: "https://id.test/yes",
		token_endpoint: "https://id.test/token",
	};
	const { fetch } = api(({ method }) =>
		method === "GET" ? reply(found) : token("one"),
	);
	const places = {
		baseUrl: "",
		authorizationUrl: "",
		tokenUrl: "",
		discoveryUrl: "https://id.test/known",
		prefix: "CLUB",
	};
	const session = await login(places, { clientId: "me", openPage, fetch });
	expect(await session.token()).toBe("one");
	expect(seen.page.host).toBe("id.test");
	expect(seen.page.searchParams.get("scope")).toBe("openid");
});

test("a group may have others", async () => {
	const { fetch, calls } = server();
	const client = new Club({ token: "t", fetch });
	await client.chat.completions.create({ text: "hi" });
	await client.admin.staff.people.roles_.list("1");
	expect(calls.map(({ url }) => new URL(url).pathname)).toEqual([
		"/api/chat/completions",
		"/api/people/1/roles",
	]);
	expect("chatCompletions" in client).toBe(false);
});
