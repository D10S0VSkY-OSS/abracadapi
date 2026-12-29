package sdk

import (
	"context"
	"net/http"
	"time"
)

// Option changes a setting of the client.
type Option func(*settings)

type settings struct {
	base string
	// credentials are those of the document, with an empty secret when it is unknown.
	credentials []credential
	// tokens gives credentials that change, and they go before the others.
	tokens  tokenSource
	timeout time.Duration
	retries int
	headers []pair
	keyName string
	http    *http.Client
	// signer signs a request with its body, for the APIs of AWS.
	signer func(sent *http.Request, body []byte, service, secret string, now time.Time) error
}

// WithBaseURL changes the address of the API.
func WithBaseURL(address string) Option {
	return func(s *settings) { s.base = address }
}

// WithTokenFunc asks for a token before each request, for those that change.
func WithTokenFunc(token func(context.Context) (string, error)) Option {
	return func(s *settings) { s.tokens = tokenFunc(token) }
}

// WithTimeout is the longest silence of the server, 60 seconds by default. Use the
// context to limit the time of a whole call.
func WithTimeout(timeout time.Duration) Option {
	return func(s *settings) { s.timeout = timeout }
}

// WithMaxRetries is how many times a call that is safe to repeat is tried again, 2 by
// default.
func WithMaxRetries(retries int) Option {
	return func(s *settings) { s.retries = retries }
}

// WithHeader adds a header to every request.
func WithHeader(name, value string) Option {
	return func(s *settings) { s.headers = append(s.headers, pair{name, value}) }
}

// WithIdempotencyHeader sends a random key in this header, such as Idempotency-Key, in
// each POST and PATCH, for an API that has one and does not say so in its document. With
// it, those calls are tried again too.
func WithIdempotencyHeader(name string) Option {
	return func(s *settings) { s.keyName = name }
}

// WithHTTPClient sends the requests with this client, for a proxy or other
// certificates. Its CheckRedirect is not used.
func WithHTTPClient(client *http.Client) Option {
	return func(s *settings) { s.http = client }
}

func withSecret(at int, secret string) Option {
	return func(s *settings) {
		if secret != "" {
			s.credentials[at].secret = secret
		}
	}
}
