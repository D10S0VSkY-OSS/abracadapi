module tests

go 1.25

require (
	bank v0.0.0
	evil v0.0.0
	more v0.0.0
	shop v0.0.0
)

replace (
	bank => ../../target/go/bank
	evil => ../../target/go/evil
	more => ../../target/go/more
	shop => ../../target/go/shop
)
