# Writes the SDKs of the test documents and uses them as anybody would.
ROOT := ../..
OUT := $(ROOT)/target/typescript
DATA := $(ROOT)/crates/cli/tests/data
BUILD := cargo run --quiet --locked -p abracadapi -- build --lang typescript
BIN := node_modules/.bin

.PHONY: ci
ci: node_modules
	rm -rf $(OUT)
	$(BUILD) $(DATA)/shop.yaml --out $(OUT)/shop
	$(BUILD) $(DATA)/hostile.yaml --out $(OUT)/evil --package evil
	$(BUILD) $(DATA)/bank.yaml --out $(OUT)/bank
	$(BUILD) $(DATA)/files.yaml --out $(OUT)/files
	$(BUILD) odd.yaml --out $(OUT)/odd --package @group/odd
	$(BIN)/biome check --error-on-warnings $(ROOT)/crates/typescript/runtime .
	$(BIN)/biome check --error-on-warnings $(OUT)/shop $(OUT)/evil $(OUT)/bank $(OUT)/files $(OUT)/odd
	$(BIN)/tsc -p $(OUT)/shop
	$(BIN)/tsc -p $(OUT)/evil
	$(BIN)/tsc -p $(OUT)/bank
	$(BIN)/tsc -p $(OUT)/files
	$(BIN)/tsc -p $(OUT)/odd
	$(BIN)/tsc
	bun test
	node smoke.mjs

node_modules: package.json bun.lock
	bun install --frozen-lockfile
	@touch $@
