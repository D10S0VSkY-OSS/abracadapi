module tests

go 1.25

require (
	bank v0.0.0
	club v0.0.0
	evil v0.0.0
	files v0.0.0
	more v0.0.0
	shop v0.0.0
)

replace (
	bank => ../../target/go/bank
	club => ../../target/go/club
	evil => ../../target/go/evil
	files => ../../target/go/files
	more => ../../target/go/more
	shop => ../../target/go/shop
)
