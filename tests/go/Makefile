# Writes the SDKs of the test documents and uses them as anybody would.
ROOT := ../..
OUT := $(ROOT)/target/go
SDKS := $(addprefix $(OUT)/,shop evil bank files club more)
DATA := $(ROOT)/crates/cli/tests/data
BUILD := cargo run --quiet --locked -p abracadapi -- build --lang go
STATICCHECK := go run honnef.co/go/tools/cmd/staticcheck@v0.8.2
RACE := $(if $(filter 1,$(shell go env CGO_ENABLED)),-race)

.PHONY: ci
ci:
	$(BUILD) $(DATA)/shop.yaml --out $(OUT)/shop
	$(BUILD) $(DATA)/hostile.yaml --out $(OUT)/evil --package evil
	$(BUILD) $(DATA)/bank.yaml --out $(OUT)/bank
	$(BUILD) $(DATA)/files.yaml --out $(OUT)/files
	$(BUILD) $(DATA)/club.yaml --names $(DATA)/club.names.yaml --out $(OUT)/club
	$(BUILD) more.yaml --out $(OUT)/more
	@# The linters look less at code that says it is generated, so here it does not say it.
	perl -i -ne 'print if $$. > 2; close ARGV if eof' $(addsuffix /*.go,$(SDKS))
	cp aws/aws_test.go $(OUT)/files
	@test -z "$$(gofmt -l . $(SDKS) | tee /dev/stderr)"
	for sdk in $(SDKS); do (cd $$sdk && go vet . && $(STATICCHECK) .) || exit 1; done
	go vet .
	cd $(OUT)/files && go test $(RACE) .
	go test $(RACE) .
