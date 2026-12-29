package sdk

import (
	"context"
	"net/url"
	"strings"
)

// linked asks for a list whose next page is in the Link header.
func linked[T any](ctx context.Context, call *request) (*Page[T], error) {
	got, err := call.open(ctx)
	if err != nil {
		return nil, err
	}
	page := &Page[T]{}
	if err := read(got.data, &page.Items); err != nil {
		return nil, err
	}
	target := nextLink(got)
	if target == nil {
		return page, nil
	}
	following := *call
	following.query, following.url = nil, target
	page.next = func(ctx context.Context) (*Page[T], error) { return linked[T](ctx, &following) }
	return page, nil
}

// nextLink is the address in <https://...>; rel="next", if it is on the same host: the
// credential must not reach another one.
func nextLink(got *answer) *url.URL {
	for _, piece := range strings.Split(strings.Join(got.Header.Values("Link"), ","), "<")[1:] {
		address, values, _ := strings.Cut(piece, ">")
		for value := range strings.SplitSeq(strings.TrimRight(values, " ,"), ";") {
			name, relation, _ := strings.Cut(strings.TrimSpace(value), "=")
			if !strings.EqualFold(name, "rel") || strings.Trim(relation, `" `) != "next" {
				continue
			}
			target, err := got.Request.URL.Parse(address)
			if err != nil || !sameOrigin(got.Request.URL, target) {
				return nil
			}
			return target
		}
	}
	return nil
}
