package sdk

import (
	"encoding/json"
	"errors"
	"reflect"
	"slices"
)

var errOther = errors.New("the value is another of the options")

// union is a value of several types, kept as it came.
type union struct{ raw json.RawMessage }

// Raw is the value as the API sent it.
func (u union) Raw() json.RawMessage { return u.raw }

// UnmarshalJSON keeps the value.
func (u *union) UnmarshalJSON(data []byte) error {
	u.raw = slices.Clone(data)
	return nil
}

// MarshalJSON writes the value as it came.
func (u union) MarshalJSON() ([]byte, error) {
	if u.raw == nil {
		return []byte("null"), nil
	}
	return u.raw, nil
}

// readOption reads a union as one of its options. An object must have the required
// fields, and each mark is a field and the only value that it can have.
func readOption[T any](u union, marks ...pair) (T, error) {
	var option, none T
	if err := json.Unmarshal(u.raw, &option); err != nil {
		return none, err
	}
	found := make(map[string]string)
	each(u.raw, func(key, value []byte) { found[plain(key)] = plain(value) })
	for _, mark := range marks {
		if found[mark.name] != mark.value {
			return none, errOther
		}
	}
	structure := reflect.TypeFor[T]()
	if structure.Kind() != reflect.Pointer || structure.Elem().Kind() != reflect.Struct {
		return option, nil
	}
	for name, isRequired := range fieldsOf(structure.Elem()) {
		if _, ok := found[name]; isRequired && !ok {
			return none, errOther
		}
	}
	return option, nil
}
