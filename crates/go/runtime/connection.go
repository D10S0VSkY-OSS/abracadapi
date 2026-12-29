package sdk

import (
	"bytes"
	"cmp"
	"context"
	"errors"
	"fmt"
	"io"
	"maps"
	"net/http"
	"net/url"
	"slices"
	"strings"
	"time"
)

const maxRedirects = 5

// connection sends the requests of a client.
type connection struct {
	settings
	silence error
}

func connect(s settings) (*connection, error) {
	base, err := url.Parse(s.base)
	if err != nil {
		return nil, fmt.Errorf("the base URL is not valid: %w", withoutAddress(err))
	}
	if (base.Scheme != "https" && base.Scheme != "http") || base.Host == "" {
		return nil, errors.New("the base URL must be a full address: use WithBaseURL")
	}
	s.base = strings.TrimRight(s.base, "/")
	if s.tokens != nil {
		isReady, err := s.tokens.prepare(&s, base)
		if err != nil {
			return nil, err
		}
		if !isReady {
			s.tokens = nil
		}
	}
	client := http.Client{}
	if s.http != nil {
		client = *s.http
	}
	// Redirects are followed here, because a credential in any header or in the query
	// must not reach another host.
	client.CheckRedirect = func(*http.Request, []*http.Request) error {
		return http.ErrUseLastResponse
	}
	s.http = &client
	silence := fmt.Errorf("no answer in %s: %w", s.timeout, context.DeadlineExceeded)
	return &connection{settings: s, silence: silence}, nil
}

// answer is a response with its body read, unless the request is a stream.
type answer struct {
	*http.Response
	data []byte
}

// build writes the request; fresh goes before the other credentials.
func (c *connection) build(
	ctx context.Context, call *request, fresh []credential,
) (*http.Request, error) {
	query, cookies := slices.Clone(call.query), slices.Clone(call.cookies)
	signed, service, keys := http.Header{}, "", ""
	for _, one := range append(fresh, c.credentials...) {
		switch {
		case one.place == inSignature:
			service, keys = one.name, cmp.Or(keys, one.secret)
		case one.secret == "":
		case one.place == inQuery:
			query = append(query, pair{one.name, one.secret})
		case one.place == inCookie:
			cookies = append(cookies, pair{one.name, one.secret})
		default:
			// When two use the same header, the first wins.
			if name, value := one.header(); signed.Get(name) == "" {
				signed.Set(name, value)
			}
		}
	}
	address, err := call.address(query)
	if err != nil {
		return nil, err
	}
	var body io.Reader
	if call.body != nil {
		body = bytes.NewReader(call.body)
	}
	built, err := http.NewRequestWithContext(ctx, call.method, address.String(), body)
	if err != nil {
		return nil, withoutAddress(err)
	}
	c.writeHeaders(built.Header, call, cookies)
	maps.Copy(built.Header, signed)
	if c.signer != nil {
		err = c.signer(built, call.body, service, keys, time.Now())
	}
	return built, err
}

func (c *connection) writeHeaders(header http.Header, call *request, cookies []pair) {
	header.Set("Accept", "application/json, */*;q=0.5")
	if call.contentType != "" {
		header.Set("Content-Type", call.contentType)
	}
	for _, one := range slices.Concat(c.headers, call.headers) {
		header.Set(one.name, one.value)
	}
	texts := make([]string, len(cookies))
	for at, one := range cookies {
		texts[at] = one.name + "=" + one.value
	}
	if len(texts) > 0 {
		header.Set("Cookie", strings.Join(texts, "; "))
	}
}

// do sends one request. The time runs only while the server has to say something.
func (c *connection) do(sent *http.Request, isStream bool) (*answer, error) {
	ctx, cancel := context.WithCancelCause(sent.Context())
	watch := newWatch(c.timeout, func() { cancel(c.silence) })
	sent = sent.WithContext(ctx)
	if sent.Body != nil {
		sent.Body = &watchedUpload{sent.Body, watch}
	}
	response, err := c.http.Do(sent)
	watch.stop()
	if err != nil {
		err = failure(ctx, err)
		cancel(nil)
		return nil, err
	}
	response.Body = &watchedBody{response.Body, watch, ctx, cancel}
	if isStream && response.StatusCode < http.StatusMultipleChoices {
		return &answer{Response: response}, nil
	}
	defer response.Body.Close()
	data, err := io.ReadAll(response.Body)
	return &answer{Response: response, data: data}, err
}

// follow sends a request and goes after its redirects.
func (c *connection) follow(sent *http.Request, isStream bool) (*answer, error) {
	got, err := c.do(sent, isStream)
	for range maxRedirects {
		if err != nil {
			return nil, err
		}
		if sent = redirected(sent, got.Response); sent == nil {
			return got, nil
		}
		got, err = c.do(sent, isStream)
	}
	return got, err
}

// redirected is the next request of a redirect, only inside the same origin. As
// browsers do, a form that was sent goes on as a GET.
func redirected(old *http.Request, response *http.Response) *http.Request {
	method := old.Method
	switch response.StatusCode {
	case http.StatusMovedPermanently, http.StatusFound:
		if method == http.MethodPost {
			method = http.MethodGet
		}
	case http.StatusSeeOther:
		if method != http.MethodHead {
			method = http.MethodGet
		}
	case http.StatusTemporaryRedirect, http.StatusPermanentRedirect:
	default:
		return nil
	}
	location := response.Header.Get("Location")
	target, err := old.URL.Parse(location)
	if err != nil || location == "" || !sameOrigin(old.URL, target) {
		return nil
	}
	next := old.Clone(old.Context())
	next.Method, next.URL, next.Host, next.Body = method, target, target.Host, nil
	if method != old.Method {
		next.Header.Del("Content-Type")
		next.GetBody, next.ContentLength = nil, 0
	}
	if next.GetBody != nil {
		// It reads the body again from memory, which cannot fail.
		next.Body, _ = next.GetBody()
	}
	return next
}

func sameOrigin(a, b *url.URL) bool {
	return a.Scheme == b.Scheme && strings.EqualFold(a.Hostname(), b.Hostname()) && port(a) == port(b)
}

func port(address *url.URL) string {
	if port := address.Port(); port != "" || address.Scheme != "https" {
		return port
	}
	return "443"
}
