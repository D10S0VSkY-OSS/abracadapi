package sdk

import (
	"bufio"
	"context"
	"io"
	"iter"
	"strings"
)

// events sends the request and reads its server-sent events one by one.
func events[T any](ctx context.Context, call *request) iter.Seq2[T, error] {
	return func(yield func(T, error) bool) {
		var none T
		call.isStream = true
		got, err := call.open(ctx)
		if err != nil {
			yield(none, err)
			return
		}
		defer got.Body.Close()
		lines := bufio.NewReader(got.Body)
		for {
			data, err := nextEvent(lines)
			if err == io.EOF {
				return
			}
			if err != nil {
				yield(none, err)
				return
			}
			var event T
			if err := read([]byte(data), &event); err != nil {
				yield(none, err)
				return
			}
			if !yield(event, nil) {
				return
			}
		}
	}
}

// nextEvent joins the lines of data of one event.
func nextEvent(lines *bufio.Reader) (string, error) {
	var data []string
	for {
		line, err := lines.ReadString('\n')
		if err != nil {
			return "", err
		}
		line = strings.TrimRight(line, "\r\n")
		if value, ok := strings.CutPrefix(line, "data:"); ok {
			data = append(data, strings.TrimPrefix(value, " "))
		}
		text := strings.Join(data, "\n")
		if line != "" || text == "" {
			continue
		}
		// Several APIs close the stream with this word instead of an event.
		if text != "[DONE]" {
			return text, nil
		}
		data = nil
	}
}
