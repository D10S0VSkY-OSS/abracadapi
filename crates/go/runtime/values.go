package sdk

import (
	"encoding/json"
	"fmt"
	"net/url"
	"strconv"
	"strings"
)

// style is how a list or an object is written in the request.
type style int

const (
	// a=1&a=2
	repeat style = iota
	// a=1,2
	comma
	// a=1 2
	space
	// a=1|2
	pipe
	// a[b]=1
	deep
	// The value as JSON.
	asJSON
)

// pairs writes a value as a parameter: none when it was not given, or is null. Every
// value goes through JSON, so it is written in only one way.
func pairs(name string, value any, style style) ([]pair, error) {
	value, _ = given(value)
	if text, ok := value.(string); ok && style != asJSON {
		return []pair{{name, text}}, nil
	}
	data, err := json.Marshal(value)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", name, err)
	}
	isObject, isList := data[0] == '{', data[0] == '['
	switch {
	case string(data) == "null":
		return nil, nil
	case style == asJSON:
		return []pair{{name, string(data)}}, nil
	case style == deep:
		return nested(nil, name, data), nil
	case !isObject && !isList:
		return []pair{{name, plain(data)}}, nil
	}
	var found []pair
	each(data, func(key, item []byte) {
		one := pair{name, plain(item)}
		if isObject {
			one.name = plain(key)
		}
		found = append(found, one)
	})
	if isList && style != repeat {
		return []pair{{name, join(found, style)}}, nil
	}
	return found, nil
}

func join(items []pair, style style) string {
	texts := make([]string, len(items))
	for at, item := range items {
		texts[at] = item.value
	}
	switch style {
	case space:
		return strings.Join(texts, " ")
	case pipe:
		return strings.Join(texts, "|")
	default:
		return strings.Join(texts, ",")
	}
}

// fields are the pairs of an object: a[b][0][c]=1, with an index only where the list
// holds other lists or objects.
func fields(data []byte) []pair {
	var found []pair
	each(data, func(key, value []byte) {
		found = nested(found, plain(key), value)
	})
	return found
}

func nested(found []pair, name string, data []byte) []pair {
	if data[0] != '{' && data[0] != '[' {
		return append(found, pair{name, plain(data)})
	}
	position := 0
	each(data, func(key, value []byte) {
		inside := plain(key)
		if data[0] == '[' && (value[0] == '{' || value[0] == '[') {
			inside = strconv.Itoa(position)
		}
		position++
		found = nested(found, name+"["+inside+"]", value)
	})
	return found
}

func encode(pairs []pair) string {
	texts := make([]string, len(pairs))
	for at, one := range pairs {
		texts[at] = url.QueryEscape(one.name) + "=" + url.QueryEscape(one.value)
	}
	return strings.Join(texts, "&")
}
