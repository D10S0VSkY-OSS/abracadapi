package tests

import (
	"io"
	"net/http"
	"strings"
	"testing"
)

// api answers in memory, and keeps what it was asked.
type api struct {
	answer func(*http.Request) *http.Response
	calls  []*http.Request
	bodies []string
}

func (a *api) RoundTrip(request *http.Request) (*http.Response, error) {
	body := ""
	if request.Body != nil {
		data, err := io.ReadAll(request.Body)
		if err != nil {
			return nil, err
		}
		body = string(data)
	}
	a.calls, a.bodies = append(a.calls, request), append(a.bodies, body)
	response := a.answer(request)
	response.Request = request
	return response, nil
}

func (a *api) client() *http.Client { return &http.Client{Transport: a} }

func reply(status int, body string, headers ...string) *http.Response {
	response := &http.Response{
		StatusCode: status, Header: http.Header{}, Body: io.NopCloser(strings.NewReader(body)),
	}
	for at := 0; at < len(headers); at += 2 {
		response.Header.Set(headers[at], headers[at+1])
	}
	return response
}

func always(status int, body string, headers ...string) *api {
	return &api{answer: func(*http.Request) *http.Response { return reply(status, body, headers...) }}
}

func check(t *testing.T, err error) {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
}

func equal[T comparable](t *testing.T, got, want T) {
	t.Helper()
	if got != want {
		t.Errorf("got %v, want %v", got, want)
	}
}
