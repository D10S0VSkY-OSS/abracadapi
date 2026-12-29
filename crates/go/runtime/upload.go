package sdk

import (
	"encoding/json"
	"io"
)

// Upload is a file to send.
type Upload struct {
	// Name is that of the file. The name of the field is used when it is empty.
	Name    string
	Content io.Reader
}

// MarshalJSON writes the content as text, for a file inside JSON.
func (u Upload) MarshalJSON() ([]byte, error) {
	if u.Content == nil {
		return []byte("null"), nil
	}
	data, err := io.ReadAll(u.Content)
	if err != nil {
		return nil, err
	}
	return json.Marshal(string(data))
}
