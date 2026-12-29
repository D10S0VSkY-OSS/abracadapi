package sdk

import (
	"encoding/json"
	"reflect"
	"slices"
)

// decode reads an object, and keeps in extra the fields that its type does not have.
func decode(data []byte, object any, extra *map[string]json.RawMessage) error {
	if err := json.Unmarshal(data, object); err != nil {
		return err
	}
	fields := fieldsOf(reflect.TypeOf(object).Elem())
	each(data, func(key, value []byte) {
		if _, ok := fields[string(key[1:len(key)-1])]; ok {
			return
		}
		name := plain(key)
		if _, ok := fields[name]; ok {
			return
		}
		if *extra == nil {
			*extra = make(map[string]json.RawMessage)
		}
		(*extra)[name] = slices.Clone(value)
	})
	return nil
}
