package sdk

import (
	"context"
	"iter"
)

// Page is one page of a list.
type Page[T any] struct {
	// Items are only those of this page; [Page.All] goes on through the next ones.
	Items []T
	next  func(context.Context) (*Page[T], error)
}

// HasNext says whether there are more pages.
func (p *Page[T]) HasNext() bool { return p.next != nil }

// Next asks for the page after this one, and it is nil after the last.
func (p *Page[T]) Next(ctx context.Context) (*Page[T], error) {
	if p.next == nil {
		return nil, nil
	}
	return p.next(ctx)
}

// All goes through the items of this page and of the next ones.
func (p *Page[T]) All(ctx context.Context) iter.Seq2[T, error] {
	return func(yield func(T, error) bool) {
		for page := p; page != nil; {
			for _, item := range page.Items {
				if !yield(item, nil) {
					return
				}
			}
			next, err := page.Next(ctx)
			if err != nil {
				var none T
				yield(none, err)
				return
			}
			page = next
		}
	}
}
