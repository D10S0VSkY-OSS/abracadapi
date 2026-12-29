/** An API whose certificate comes from a private authority. */

import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
	ConnectionFailed,
	Shop,
} from "../../target/typescript/shop/src/index.js";

let folder = "";
let server: ReturnType<typeof Bun.serve>;

beforeAll(async () => {
	folder = await mkdtemp(join(tmpdir(), "abracadapi-"));
	const names = "subjectAltName=DNS:localhost";
	const made = Bun.spawnSync(
		`openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost -addext ${names} -keyout key.pem -out ca.pem`.split(
			" ",
		),
		{ cwd: folder, stderr: "ignore" },
	);
	expect(made.exitCode).toBe(0);
	server = Bun.serve({
		port: 0,
		tls: {
			cert: Bun.file(join(folder, "ca.pem")),
			key: Bun.file(join(folder, "key.pem")),
		},
		fetch: () => Response.json({ id: "1", kind: "toy" }),
	});
});

afterAll(async () => {
	await server.stop(true);
	await rm(folder, { recursive: true });
});

test("another fetch can trust it", async () => {
	const baseUrl = `https://localhost:${server.port}`;
	const ca = Bun.file(join(folder, "ca.pem"));
	const alone = new Shop({ baseUrl, maxRetries: 0 });
	await expect(alone.items.get("1")).rejects.toThrow(ConnectionFailed);
	const client = new Shop({
		baseUrl,
		fetch: (url, init) => fetch(url, { ...init, tls: { ca } }),
	});
	expect((await client.items.get("1")).id).toBe("1");
});

test("Node and Bun trust it with a variable", async () => {
	const file = join(
		import.meta.dir,
		"../../target/typescript/shop/dist/index.js",
	);
	const code = `import { Shop } from ${JSON.stringify(file)};
		const client = new Shop({ baseUrl: "https://localhost:${server.port}" });
		console.log((await client.items.get("1")).id);`;
	for (const program of ["node", "bun"]) {
		const running = Bun.spawn([program, "--input-type=module", "-e", code], {
			env: { ...process.env, NODE_EXTRA_CA_CERTS: join(folder, "ca.pem") },
		});
		expect(await new Response(running.stdout).text()).toBe("1\n");
	}
});
