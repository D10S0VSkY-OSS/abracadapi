package sdk

import (
	"encoding/json"
	"time"
)

// Time is a date and time that the API returns.
type Time struct {
	time.Time
	// Text is what the API sent when it is not a date in a known form; then the time
	// is zero.
	Text string
}

// UnmarshalJSON reads RFC 3339, also without a zone, which is taken as UTC, or with a
// space instead of the T. Anything else goes to Text.
func (t *Time) UnmarshalJSON(data []byte) error {
	text := plain(data)
	layouts := []string{
		time.RFC3339, "2006-01-02T15:04:05", "2006-01-02 15:04:05Z07:00", time.DateTime,
	}
	for _, layout := range layouts {
		if read, err := time.Parse(layout, text); err == nil {
			*t = Time{Time: read}
			return nil
		}
	}
	*t = Time{Text: text}
	return nil
}

// MarshalJSON writes the time as RFC 3339, or the text that was not a date.
func (t Time) MarshalJSON() ([]byte, error) {
	if t.Text != "" {
		return json.Marshal(t.Text)
	}
	return t.Time.MarshalJSON()
}
