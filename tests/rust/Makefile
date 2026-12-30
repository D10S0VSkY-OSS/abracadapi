# Writes the SDKs of the test documents and uses them as anybody would.
ROOT := ../..
OUT := $(ROOT)/target/rust
DATA := $(ROOT)/crates/cli/tests/data
BUILD := cargo run --quiet --locked --manifest-path $(ROOT)/Cargo.toml -p abracadapi -- build --lang rust
CARGO := cd $(OUT) && CARGO_TARGET_DIR=$(abspath $(OUT))/target

.PHONY: ci
ci:
	mkdir -p $(OUT)
	cp -r Cargo.toml Cargo.lock rustfmt.toml lib.rs tests $(OUT)
	$(BUILD) $(DATA)/shop.yaml --out $(OUT)/shop
	$(BUILD) $(DATA)/hostile.yaml --out $(OUT)/evil --package evil
	$(BUILD) $(DATA)/bank.yaml --out $(OUT)/bank
	$(BUILD) $(DATA)/files.yaml --out $(OUT)/files
	$(BUILD) $(DATA)/club.yaml --names $(DATA)/club.names.yaml --out $(OUT)/club
	$(BUILD) zoo.yaml --out $(OUT)/zoo
	$(CARGO) cargo fmt --all --check
	$(CARGO) cargo clippy --quiet --workspace --all-targets --locked -- -D warnings
	$(CARGO) RUSTDOCFLAGS="-D warnings" cargo doc --quiet --workspace --no-deps --locked
	$(CARGO) cargo test --quiet --workspace --locked
