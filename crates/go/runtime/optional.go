package sdk

import "encoding/json"

// Optional is a value that may be left out. Its zero value was not given, and it is
// not sent; the one of [Null] is sent as null.
type Optional[T any] struct {
	value  *T
	isNull bool
}

// Some gives the value.
func Some[T any](value T) Optional[T] {
	return Optional[T]{value: &value}
}

// Null is sent as null.
func Null[T any]() Optional[T] {
	return Optional[T]{isNull: true}
}

// Get returns the value, and whether there is one.
func (o Optional[T]) Get() (T, bool) {
	if o.value == nil {
		var none T
		return none, false
	}
	return *o.value, true
}

// IsNull says whether it is sent as null.
func (o Optional[T]) IsNull() bool {
	return o.isNull
}

// IsZero says whether it was not given.
func (o Optional[T]) IsZero() bool {
	return o.value == nil && !o.isNull
}

// MarshalJSON writes the value or null.
func (o Optional[T]) MarshalJSON() ([]byte, error) {
	return json.Marshal(o.value)
}

func (o Optional[T]) unwrap() (any, bool) {
	if o.value == nil {
		return nil, o.isNull
	}
	return *o.value, true
}

// wrapper is a value around another one.
type wrapper interface {
	// unwrap returns the value inside, and whether it was given.
	unwrap() (any, bool)
}

// given opens the wrappers around a value and says whether there is one.
func given(value any) (any, bool) {
	for {
		inside, ok := value.(wrapper)
		if !ok {
			return value, true
		}
		if value, ok = inside.unwrap(); !ok {
			return nil, false
		}
	}
}
