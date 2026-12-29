package sdk

import "encoding/json"

// named is a field whose name does not fit in a tag.
type named struct {
	name  string
	value any
}

// addFields writes an object with more fields.
func addFields(object any, more ...named) ([]byte, error) {
	data, err := json.Marshal(object)
	if err != nil {
		return nil, err
	}
	data = data[:len(data)-1]
	for _, field := range more {
		if _, ok := given(field.value); !ok {
			continue
		}
		name, _ := json.Marshal(field.name)
		value, err := json.Marshal(field.value)
		if err != nil {
			return nil, err
		}
		if len(data) > 1 {
			data = append(data, ',')
		}
		data = append(append(append(data, name...), ':'), value...)
	}
	return append(data, '}'), nil
}
