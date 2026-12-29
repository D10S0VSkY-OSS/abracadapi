/** Credentials: several at once, tokens that change and OAuth. */

import { afterEach, expect, spyOn, test } from "bun:test";
import {
	Bank,
	type BankOptions,
	NotAuthenticated,
} from "../../target/typescript/bank/src/index.js";
import { api, reply } from "./api.js";

const ID = { clientId: "me", clientSecret: "s3cret" };

/** Gives tokens t1, t2… and refuses the ones that it was told to forget. */
class Server {
	onlyBody = false;
	life: number | undefined = 3600;
	readonly asked: Request[] = [];
	readonly forgotten = new Set<string | null>();
	readonly calls: Request[] = [];
	#given = 0;

	client(options: BankOptions = {}): Bank {
		return new Bank({
			fetch: api((one) => this.#answer(one)).fetch,
			...options,
		});
	}

	sent(): (string | null)[] {
		return this.calls.map((call) => call.headers.get("authorization"));
	}

	#answer(request: Request): Response {
		if (new URL(request.url).pathname === "/oauth/token") {
			return this.#token(request);
		}
		this.calls.push(request);
		const isKnown = !this.forgotten.has(request.headers.get("authorization"));
		return reply({ name: "Ada" }, isKnown ? 200 : 401);
	}

	#token(request: Request): Response {
		this.asked.push(request);
		if (this.onlyBody && request.headers.has("authorization")) {
			return reply({ error: "invalid_client" }, 401);
		}
		this.#given += 1;
		return reply({ access_token: `t${this.#given}`, expires_in: this.life });
	}
}

afterEach(() => {
	for (const name of ["TOKEN", "APP_KEY", "CLIENT_ID", "CLIENT_SECRET"]) {
		delete process.env[`BANK_${name}`];
	}
});

test("a client id is changed for a token once", async () => {
	const server = new Server();
	const client = server.client({ ...ID, scopes: "read" });
	await client.accounts.getMe();
	await client.accounts.getMe();
	expect(server.sent()).toEqual(["Bearer t1", "Bearer t1"]);
	expect(server.asked).toHaveLength(1);
	expect(server.asked[0]?.url).toBe("https://bank.test/oauth/token");
	expect(await server.asked[0]?.text()).toBe(
		"grant_type=client_credentials&scope=read",
	);
	expect(server.asked[0]?.headers.get("authorization")).toBe(
		`Basic ${btoa("me:s3cret")}`,
	);
});

test("a server that only takes the secret in the body", async () => {
	const server = new Server();
	server.onlyBody = true;
	await server.client(ID).accounts.getMe();
	expect(await server.asked[1]?.text()).toContain("client_secret=s3cret");
	expect(server.sent()).toEqual(["Bearer t1"]);
});

test("a forgotten token is asked for again only once", async () => {
	const server = new Server();
	const client = server.client(ID);
	await client.accounts.getMe();
	server.forgotten.add("Bearer t1");
	await client.accounts.getMe();
	expect(server.sent()).toEqual(["Bearer t1", "Bearer t1", "Bearer t2"]);
	server.forgotten.add("Bearer t2").add("Bearer t3");
	await expect(client.accounts.getMe()).rejects.toThrow(NotAuthenticated);
	expect(server.asked).toHaveLength(3);
});

test("an expired token is not used", async () => {
	const server = new Server();
	const client = server.client(ID);
	const now = spyOn(performance, "now").mockReturnValue(0);
	await client.accounts.getMe();
	now.mockReturnValue(3_569_000);
	await client.accounts.getMe();
	now.mockReturnValue(3_571_000);
	await client.accounts.getMe();
	now.mockRestore();
	expect(server.sent()).toEqual(["Bearer t1", "Bearer t1", "Bearer t2"]);
});

test("calls at the same time share one token", async () => {
	const server = new Server();
	const client = server.client(ID);
	const five = () =>
		Promise.all(Array.from({ length: 5 }, () => client.accounts.getMe()));
	await five();
	expect(server.asked).toHaveLength(1);
	server.forgotten.add("Bearer t1");
	await five();
	expect(server.asked).toHaveLength(2);
});

test("a secret is only sent over https", () => {
	const tokenUrl = "http://bank.test/token";
	expect(() => new Bank({ ...ID, tokenUrl })).toThrow("https");
	new Bank({ ...ID, tokenUrl: "http://localhost:1/token" });
});

test("a server of tokens that refuses", async () => {
	const { fetch, calls } = api(() => reply({ error: "no" }, 400));
	const client = new Bank({ ...ID, fetch });
	await expect(client.accounts.getMe()).rejects.toThrow(NotAuthenticated);
	expect(calls).toHaveLength(2);
});

test("several credentials go together", async () => {
	const server = new Server();
	const all = { token: "jwt", appKey: "k", person: "ada:pw" };
	await server.client(all).accounts.listRates();
	await server.client({ person: "ada:pw" }).accounts.getMe();
	expect(server.sent()).toEqual(["Bearer jwt", "Basic YWRhOnB3"]);
	expect(new URL(server.calls[0]?.url ?? "").search).toBe("?key=k");
});

test("the word bearer is not repeated", async () => {
	const server = new Server();
	await server.client({ token: "bearer jwt" }).accounts.getMe();
	expect(server.sent()).toEqual(["Bearer jwt"]);
});

test("credentials come from variables", async () => {
	const server = new Server();
	process.env.BANK_APP_KEY = "k";
	process.env.BANK_CLIENT_ID = "me";
	process.env.BANK_CLIENT_SECRET = "s3cret";
	await server.client().accounts.getMe();
	process.env.BANK_TOKEN = "own";
	await server.client(ID).accounts.getMe();
	expect(server.sent()).toEqual(["Bearer t1", "Bearer own"]);
	expect(new URL(server.calls[0]?.url ?? "").search).toBe("?key=k");
});

test("a token may be a function", async () => {
	const server = new Server();
	const tokens = ["a", "b"];
	const token = async () => tokens.shift() ?? "";
	const client = server.client({ token });
	await client.accounts.getMe();
	await client.accounts.getMe();
	expect(server.sent()).toEqual(["Bearer a", "Bearer b"]);
});
