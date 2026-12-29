package sdk

import (
	"context"
	"encoding/json"
	"errors"
	"slices"
)

// cursor asks for {"data": [...], "has_more": true}. The next page starts after the
// last id.
func cursor[T any](ctx context.Context, call *request, parameter string) (*Page[T], error) {
	data, err := call.Bytes(ctx)
	if err != nil {
		return nil, err
	}
	var reply struct {
		Data    []T  `json:"data"`
		HasMore bool `json:"has_more"`
	}
	if err := read(data, &reply); err != nil {
		return nil, err
	}
	page := &Page[T]{Items: reply.Data}
	if !reply.HasMore || len(reply.Data) == 0 {
		return page, nil
	}
	last, err := lastID(data)
	if err != nil {
		return nil, err
	}
	following := *call
	following.query = slices.DeleteFunc(slices.Clone(call.query), func(one pair) bool {
		return one.name == parameter || one.name == "ending_before"
	})
	following.query = append(following.query, pair{parameter, last})
	page.next = func(ctx context.Context) (*Page[T], error) {
		return cursor[T](ctx, &following, parameter)
	}
	return page, nil
}

func lastID(data []byte) (string, error) {
	var reply struct {
		Data []struct {
			ID json.RawMessage `json:"id"`
		} `json:"data"`
	}
	if err := read(data, &reply); err != nil {
		return "", err
	}
	last := plain(reply.Data[len(reply.Data)-1].ID)
	if last == "" {
		err := errors.New("the last item has no id to go on from")
		return "", &UnexpectedReplyError{Body: data, Err: err}
	}
	return last, nil
}
