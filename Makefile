PY := target/venv/bin
OUT := target/python

.PHONY: ci fmt lint test python typescript go rust action

ci: fmt lint test python typescript go rust action

typescript go rust:
	$(MAKE) -C tests/$@ ci

fmt:
	cargo fmt --all --check

lint:
	cargo clippy --workspace --all-targets --locked -- -D warnings

test:
	cargo test --workspace --locked --quiet

# The pull request of `action.yml`.
action:
	cargo build --quiet --locked -p abracadapi
	tests/action/test.sh

# Writes the SDKs and uses them as anybody would.
python: target/venv
	cargo run --quiet --locked -p abracadapi -- build crates/cli/tests/data/shop.yaml --out $(OUT)/shop
	cargo run --quiet --locked -p abracadapi -- build crates/cli/tests/data/hostile.yaml --out $(OUT)/evil --package evil
	cargo run --quiet --locked -p abracadapi -- build crates/cli/tests/data/bank.yaml --out $(OUT)/bank
	cargo run --quiet --locked -p abracadapi -- build crates/cli/tests/data/files.yaml --out $(OUT)/files
	cargo run --quiet --locked -p abracadapi -- build crates/cli/tests/data/club.yaml --names crates/cli/tests/data/club.names.yaml --out $(OUT)/club
	$(PY)/ruff check $(OUT) tests/python
	$(PY)/ty check --python-version 3.12 --python $(PY)/python $(OUT)/shop $(OUT)/evil $(OUT)/bank $(OUT)/files $(OUT)/club
	for one in shop evil bank files club; do $(PY)/mypy --python-executable $(PY)/python $(OUT)/$$one || exit 1; done
	cargo run --quiet --locked -p abracadapi -- skill crates/cli/tests/data/shop.yaml --allow-write --out $(OUT)/shop-skill
	$(PY)/agentskills validate $(OUT)/shop-skill
	PYTHONPATH=$(OUT)/shop:$(OUT)/evil:$(OUT)/bank:$(OUT)/files:$(OUT)/club $(PY)/pytest -q -p no:cacheprovider tests/python

target/venv:
	uv venv --quiet --python 3.12 $@
	uv pip install --quiet --python $@ httpx mypy pydantic pytest ruff skills-ref ty
