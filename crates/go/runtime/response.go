package sdk

import (
	"bytes"
	"context"
	"io"
	"net/http"
)

type responseKey struct{}

// WithResponse gives a context whose calls leave their last response in to, also those
// that end in an error. Its body can be read again, except when the call gives events.
func WithResponse(ctx context.Context, to **http.Response) context.Context {
	return context.WithValue(ctx, responseKey{}, to)
}

func (a *answer) leave(ctx context.Context) {
	to, ok := ctx.Value(responseKey{}).(**http.Response)
	if !ok {
		return
	}
	copied := *a.Response
	copied.Body = io.NopCloser(bytes.NewReader(a.data))
	*to = &copied
}
