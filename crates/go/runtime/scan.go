package sdk

import (
	"bytes"
	"encoding/json"
)

// each visits the fields of an object, or the items of a list with an empty key. The
// data must be valid JSON; anything else has nothing inside.
func each(data []byte, visit func(key, value []byte)) {
	if len(data) == 0 || (data[0] != '{' && data[0] != '[') {
		return
	}
	at := nextToken(data, 1)
	for at < len(data) && data[at] != '}' && data[at] != ']' {
		var key []byte
		if data[0] == '{' {
			end := valueEnd(data, at)
			key = data[at:end]
			at = nextToken(data, end)
		}
		end := valueEnd(data, at)
		visit(key, data[at:end])
		at = nextToken(data, end)
	}
}

// nextToken goes over spaces, commas and colons.
func nextToken(data []byte, at int) int {
	for at < len(data) && (data[at] <= ' ' || data[at] == ',' || data[at] == ':') {
		at++
	}
	return at
}

// valueEnd is the position after the value that starts at at.
func valueEnd(data []byte, at int) int {
	switch data[at] {
	case '"':
		return stringEnd(data, at)
	case '{', '[':
		return blockEnd(data, at)
	}
	for at < len(data) && data[at] > ' ' && bytes.IndexByte([]byte(",:]}"), data[at]) < 0 {
		at++
	}
	return at
}

func blockEnd(data []byte, at int) int {
	for depth := 0; at < len(data); {
		switch data[at] {
		case '"':
			at = stringEnd(data, at)
			continue
		case '{', '[':
			depth++
		case '}', ']':
			depth--
		}
		at++
		if depth == 0 {
			return at
		}
	}
	return at
}

func stringEnd(data []byte, at int) int {
	for at++; at < len(data); at++ {
		switch data[at] {
		case '\\':
			at++
		case '"':
			return at + 1
		}
	}
	return len(data)
}

// plain is a JSON value as text: a string without its quotes, and nothing for null.
func plain(data []byte) string {
	if len(data) > 1 && data[0] == '"' {
		if bytes.IndexByte(data, '\\') < 0 {
			return string(data[1 : len(data)-1])
		}
		var text string
		if json.Unmarshal(data, &text) == nil {
			return text
		}
	}
	if string(data) == "null" {
		return ""
	}
	return string(data)
}
