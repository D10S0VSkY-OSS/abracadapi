package sdk

import "encoding/json"

// choice is one of the values that a parameter takes.
type choice struct{ value any }

// MarshalJSON writes the value that was chosen.
func (c choice) MarshalJSON() ([]byte, error) { return json.Marshal(c.value) }

func (c choice) unwrap() (any, bool) { return c.value, true }
