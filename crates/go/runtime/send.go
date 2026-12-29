package sdk

import (
	"context"
	"encoding/json"
	"errors"
	"math/rand/v2"
	"net/http"
	"strconv"
	"time"
)

const longestWait = 60 * time.Second

// Nothing sends the request and only looks at the status.
func (r *request) Nothing(ctx context.Context) error {
	_, err := r.open(ctx)
	return err
}

// Bytes returns the answer as it comes.
func (r *request) Bytes(ctx context.Context) ([]byte, error) {
	got, err := r.open(ctx)
	if err != nil {
		return nil, err
	}
	return got.data, nil
}

// Text returns the answer as text.
func (r *request) Text(ctx context.Context) (string, error) {
	data, err := r.Bytes(ctx)
	return string(data), err
}

// Into reads the answer, which is JSON.
func (r *request) Into(ctx context.Context, reply any) error {
	data, err := r.Bytes(ctx)
	if err != nil {
		return err
	}
	return read(data, reply)
}

func read(data []byte, reply any) error {
	if err := json.Unmarshal(data, reply); err != nil {
		return &UnexpectedReplyError{Body: data, Err: err}
	}
	return nil
}

// open sends the request, tries again when it is safe, and checks the status.
func (r *request) open(ctx context.Context) (*answer, error) {
	if r.err != nil {
		return nil, r.err
	}
	for attempt := 0; ; attempt++ {
		got, err := r.api.signed(ctx, r)
		wait, isLast := r.wait(attempt, got, err)
		if ctx.Err() != nil || isLast {
			return checked(got, err)
		}
		timer := time.NewTimer(wait)
		select {
		case <-timer.C:
		case <-ctx.Done():
			timer.Stop()
			return nil, failure(ctx, ctx.Err())
		}
	}
}

func checked(got *answer, err error) (*answer, error) {
	if err != nil {
		return nil, err
	}
	if got.StatusCode < 200 || got.StatusCode > 299 {
		return nil, &APIError{StatusCode: got.StatusCode, Header: got.Header, Body: got.data}
	}
	return got, nil
}

// signed sends the request with its credentials, and once more when the API forgot a
// token before the time that it said.
func (c *connection) signed(ctx context.Context, call *request) (*answer, error) {
	if c.tokens == nil {
		return c.sign(ctx, call, nil)
	}
	for isAgain := false; ; isAgain = true {
		fresh, err := c.tokens.credential(ctx, c)
		if err != nil {
			return nil, err
		}
		got, err := c.sign(ctx, call, []credential{fresh})
		isRefused := err == nil && got.StatusCode == http.StatusUnauthorized
		if !isRefused || isAgain || !c.tokens.forget(fresh.secret) {
			return got, err
		}
	}
}

func (c *connection) sign(ctx context.Context, call *request, fresh []credential) (*answer, error) {
	built, err := c.build(ctx, call, fresh)
	if err != nil {
		return nil, err
	}
	return c.follow(built, call.isStream)
}

// wait is the time before trying again. The last attempt has none.
func (r *request) wait(attempt int, got *answer, err error) (time.Duration, bool) {
	isRefused := err == nil && got.StatusCode == http.StatusTooManyRequests
	if attempt >= r.api.retries || (!isRepeatable(r.method) && !isRefused) {
		return 0, true
	}
	if err != nil {
		var lost *ConnectionError
		return backoff(attempt), !errors.As(err, &lost)
	}
	switch got.StatusCode {
	case http.StatusRequestTimeout, http.StatusTooManyRequests, http.StatusInternalServerError,
		http.StatusBadGateway, http.StatusServiceUnavailable, http.StatusGatewayTimeout:
	default:
		return 0, true
	}
	asked, err := strconv.ParseFloat(got.Header.Get("Retry-After"), 64)
	if err != nil {
		return backoff(attempt), false
	}
	return time.Duration(asked * float64(time.Second)), !(asked <= longestWait.Seconds())
}

func isRepeatable(method string) bool {
	switch method {
	case http.MethodGet, http.MethodHead, http.MethodOptions, http.MethodPut, http.MethodDelete:
		return true
	}
	return false
}

func backoff(attempt int) time.Duration {
	wait := min(500*time.Millisecond<<min(attempt, 10), 8*time.Second)
	return time.Duration(float64(wait) * (0.75 + rand.Float64()/2))
}
