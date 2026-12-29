package sdk

import (
	"reflect"
	"strings"
	"sync"
)

// known has, for each type, whether each of its fields is required.
var known sync.Map

func fieldsOf(structure reflect.Type) map[string]bool {
	if found, ok := known.Load(structure); ok {
		return found.(map[string]bool)
	}
	found := make(map[string]bool, structure.NumField())
	for at := range structure.NumField() {
		if tag := structure.Field(at).Tag.Get("json"); tag != "-" {
			name, options, _ := strings.Cut(tag, ",")
			found[name] = options == ""
		}
	}
	known.Store(structure, found)
	return found
}
