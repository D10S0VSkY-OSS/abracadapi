package tests

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"encoding/pem"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"testing/synctest"
	"time"

	"shop"
)

const toy = `{"id": "1", "kind": "toy", "class": "a", "created_at": "2026-01-02T03:04:05Z"}`

func newShop(t *testing.T, a *api, options ...shop.Option) *shop.Client {
	t.Helper()
	options = append([]shop.Option{shop.WithToken("secret"), shop.WithHTTPClient(a.client())}, options...)
	client, err := shop.New(options...)
	check(t, err)
	return client
}

func TestACallCarriesItsValuesAndTheCredential(t *testing.T) {
	a := always(200, "["+toy+"]")
	page, err := newShop(t, a).Items.List(t.Context(), shop.ItemsListParams{
		Page:   shop.Some[int64](2),
		Kinds:  shop.Some([]shop.Kind{shop.KindToy, shop.KindFood}),
		Filter: shop.Some(shop.ItemsListFilterParam{Min: shop.Some[int64](3)}),
	})
	check(t, err)
	address := a.calls[0].URL
	equal(t, address.Scheme+"://"+address.Host+address.Path, "https://eu.shop.test/v1/items")
	equal(t, address.Query().Encode(), "filter%5Bmin%5D=3&kinds=toy%2Cfood&page=2")
	equal(t, a.calls[0].Header.Get("X-Key"), "secret")
	equal(t, *page.Items[0].Class, "a")
	equal(t, page.Items[0].CreatedAt.Time, time.Date(2026, 1, 2, 3, 4, 5, 0, time.UTC))
}

func TestWhatWasNotGivenIsNotSentAndNullIsNull(t *testing.T) {
	a := always(201, toy)
	client := newShop(t, a)
	_, err := client.Items.Create(t.Context(), shop.ItemsCreateParams{Kind: "toy"})
	check(t, err)
	_, err = client.Items.Create(t.Context(), shop.ItemsCreateParams{
		Kind:  shop.KindToy,
		Price: shop.Null[float64](),
		Class: shop.Some("b"),
		Parts: shop.Some([]shop.NewItemParam{{Kind: shop.KindFood}}),
	})
	check(t, err)
	equal(t, a.bodies[0], `{"kind":"toy"}`)
	equal(t, a.bodies[1], `{"kind":"toy","price":null,"class":"b","parts":[{"kind":"food"}]}`)
	equal(t, a.calls[0].Header.Get("Content-Type"), "application/json")
}

func TestValuesAndFieldsOutsideTheDocumentAreKept(t *testing.T) {
	a := always(200, ` {"id": "1", "kind": "new", "more": [1, "]"], "parent": {"id": "2", "kind": "toy", "in": {}}}`)
	item, err := newShop(t, a).Items.Get(t.Context(), "1")
	check(t, err)
	equal(t, item.Kind, "new")
	equal(t, fmt.Sprintf("%s", item.Extra), `map[more:[1, "]"]]`)
	equal(t, fmt.Sprintf("%s", item.Parent.Extra), "map[in:{}]")
	equal(t, item.Price, nil)
}

func TestADateInAnotherFormStaysReachable(t *testing.T) {
	a := always(200, `{"id": "1", "kind": "toy", "created_at": "yesterday"}`)
	item, err := newShop(t, a).Items.Get(t.Context(), "1")
	check(t, err)
	equal(t, item.CreatedAt.Text, "yesterday")
	equal(t, item.CreatedAt.IsZero(), true)
	a = always(200, `{"id": "1", "kind": "toy", "created_at": "2026-01-02T03:04:05.5"}`)
	item, err = newShop(t, a).Items.Get(t.Context(), "1")
	check(t, err)
	equal(t, item.CreatedAt.Time, time.Date(2026, 1, 2, 3, 4, 5, 5e8, time.UTC))
}

func TestAPathValueCannotChangeTheOperation(t *testing.T) {
	a := always(200, toy)
	client := newShop(t, a)
	_, err := client.Items.Get(t.Context(), "a/../b?c#d")
	check(t, err)
	equal(t, a.calls[0].URL.RequestURI(), "/v1/items/a%2F..%2Fb%3Fc%23d")
	for _, wrong := range []string{"", ".", ".."} {
		if _, err := client.Items.Get(t.Context(), wrong); err == nil {
			t.Errorf("%q was sent", wrong)
		}
	}
	equal(t, len(a.calls), 1)
}

func TestPagesStayInTheSameHost(t *testing.T) {
	links := map[string]string{
		"1": `<https://eu.shop.test/v1/items?page=1>; rel="prev", </v1/items?page=2&a=1,2>; rel="next"`,
		"2": `<https://evil.test/items?page=3>; rel="next"`,
	}
	a := &api{answer: func(request *http.Request) *http.Response {
		equal(t, request.URL.Host, "eu.shop.test")
		number := request.URL.Query().Get("page")
		return reply(200, `[{"id": "`+number+`", "kind": "toy"}]`, "Link", links[number])
	}}
	page, err := newShop(t, a).Items.List(t.Context(), shop.ItemsListParams{Page: shop.Some[int64](1)})
	check(t, err)
	equal(t, page.HasNext(), true)
	ids := ""
	for item, err := range page.All(t.Context()) {
		check(t, err)
		ids += item.ID
	}
	equal(t, ids, "12")
	equal(t, a.calls[1].Header.Get("X-Key"), "secret")
}

func TestRedirects(t *testing.T) {
	a := always(302, "", "Location", "https://evil.test/")
	_, err := newShop(t, a).Items.Get(t.Context(), "1")
	var status *shop.APIError
	if !errors.As(err, &status) || status.StatusCode != 302 || len(a.calls) != 1 {
		t.Errorf("%v after %d calls", err, len(a.calls))
	}
	a = &api{answer: func(request *http.Request) *http.Response {
		if request.URL.Path == "/v1/items" {
			return reply(307, "", "Location", "/v2/items")
		}
		return reply(200, toy)
	}}
	_, err = newShop(t, a).Items.Create(t.Context(), shop.ItemsCreateParams{Kind: "toy"})
	check(t, err)
	equal(t, a.calls[1].Method+a.bodies[1], `POST{"kind":"toy"}`)
}

func TestOnlySafeCallsAreRepeated(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		a := always(503, "")
		client := newShop(t, a)
		_, err := client.Items.Get(t.Context(), "1")
		equal(t, errors.Is(err, shop.ErrServer), true)
		_, err = client.Items.Create(t.Context(), shop.ItemsCreateParams{Kind: "toy"})
		equal(t, errors.Is(err, shop.ErrServer), true)
		equal(t, len(a.calls), 4)
	})
}

func TestACallWithAKeyIsRepeatedWithTheSameOne(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		a := always(503, "")
		client := newShop(t, a, shop.WithMaxRetries(1), shop.WithIdempotencyHeader("Idempotency-Key"))
		photo := shop.ItemsUploadPhotoParams{File: shop.Upload{Name: "a", Content: strings.NewReader("x")}}
		_ = client.Items.UploadPhoto(t.Context(), "1", photo)
		_ = client.Items.UploadPhoto(t.Context(), "1", photo)
		photo.IdempotencyKey = shop.Some("mine")
		_ = client.Items.UploadPhoto(t.Context(), "1", photo)
		_, _ = client.Items.Create(t.Context(), shop.ItemsCreateParams{Kind: "toy"})
		equal(t, len(a.calls), 8)
		key := func(at int) string { return a.calls[at].Header.Get("Idempotency-Key") }
		equal(t, len(key(0)), 36)
		equal(t, key(1), key(0))
		equal(t, key(2) == key(0), false)
		equal(t, key(4)+key(5), "minemine")
		equal(t, len(key(6)), 36)
		equal(t, key(7), key(6))
	})
}

func TestTheOriginalResponseIsThere(t *testing.T) {
	var response *http.Response
	ctx := shop.WithResponse(t.Context(), &response)
	_, err := newShop(t, always(200, toy, "X-Id", "7")).Items.Get(ctx, "1")
	check(t, err)
	equal(t, response.Header.Get("X-Id"), "7")
	body, err := io.ReadAll(response.Body)
	check(t, err)
	equal(t, string(body), toy)
	_, err = newShop(t, always(404, "")).Items.Get(ctx, "1")
	equal(t, errors.Is(err, shop.ErrNotFound), true)
	equal(t, response.StatusCode, 404)
}

func TestTheServerSaysHowLongToWait(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		a := always(429, "", "Retry-After", "7")
		client := newShop(t, a, shop.WithMaxRetries(1))
		start := time.Now()
		_, err := client.Items.Create(t.Context(), shop.ItemsCreateParams{Kind: "toy"})
		equal(t, errors.Is(err, shop.ErrTooManyRequests), true)
		equal(t, time.Since(start), 7*time.Second)
		equal(t, len(a.calls), 2)
		a = always(429, "", "Retry-After", "3600")
		_, _ = newShop(t, a).Items.Get(t.Context(), "1")
		equal(t, len(a.calls), 1)
	})
}

func TestErrors(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		a := &http.Client{Transport: broken{}}
		client := newShop(t, always(200, ""), shop.WithHTTPClient(a))
		_, err := client.Items.Get(t.Context(), "1")
		var lost *shop.ConnectionError
		equal(t, errors.As(err, &lost), true)
		equal(t, err.Error(), "no connection: no route")
	})
	_, err := newShop(t, always(404, `{"why": "gone"}`)).Items.Get(t.Context(), "1")
	equal(t, errors.Is(err, shop.ErrNotFound), true)
	var status *shop.APIError
	equal(t, errors.As(err, &status), true)
	equal(t, string(status.Body), `{"why": "gone"}`)
	_, err = newShop(t, always(200, "hello")).Items.Get(t.Context(), "1")
	var unexpected *shop.UnexpectedReplyError
	equal(t, errors.As(err, &unexpected), true)
}

type broken struct{}

func (broken) RoundTrip(*http.Request) (*http.Response, error) { return nil, errors.New("no route") }

func TestAFileAndItsFields(t *testing.T) {
	a := always(204, "")
	err := newShop(t, a).Items.UploadPhoto(t.Context(), "1", shop.ItemsUploadPhotoParams{
		File: shop.Upload{Name: "a.png", Content: strings.NewReader("PNG")},
		Note: shop.Some("ñ"),
	})
	check(t, err)
	for _, want := range []string{`name="file"; filename="a.png"`, "image/png", "name=\"note\"\r\n\r\nñ"} {
		equal(t, strings.Contains(a.bodies[0], want), true)
	}
}

func TestEventsArriveOneByOne(t *testing.T) {
	text := "data: {\"word\":\ndata: \"a\"}\n\n: ping\n\ndata: {\"word\": \"b\"}\r\n\r\ndata: [DONE]\n\n"
	words := ""
	client := newShop(t, always(200, text))
	for event, err := range client.Chat.Ask(t.Context(), shop.ChatAskParams{Text: "hi"}) {
		check(t, err)
		words += *event.Word
	}
	equal(t, words, "ab")
	for _, err := range newShop(t, always(404, "")).Chat.Ask(t.Context(), shop.ChatAskParams{}) {
		equal(t, errors.Is(err, shop.ErrNotFound), true)
	}
}

func TestASilentServer(t *testing.T) {
	server := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(200)
		_, _ = w.Write([]byte("data: {\"word\": \"a\"}\n\n"))
		w.(http.Flusher).Flush()
		<-r.Context().Done()
	}))
	defer server.Close()
	authority := x509.NewCertPool()
	authority.AppendCertsFromPEM(pem.EncodeToMemory(
		&pem.Block{Type: "CERTIFICATE", Bytes: server.Certificate().Raw},
	))
	// A private certificate authority, as the README says.
	transport := &http.Transport{TLSClientConfig: &tls.Config{RootCAs: authority}}
	client, err := shop.New(
		shop.WithBaseURL(server.URL), shop.WithTimeout(200*time.Millisecond),
		shop.WithHTTPClient(&http.Client{Transport: transport}),
	)
	check(t, err)
	var last error
	words := ""
	for event, err := range client.Chat.Ask(t.Context(), shop.ChatAskParams{Text: "hi"}) {
		if last = err; err == nil {
			words += *event.Word
		}
	}
	equal(t, words, "a")
	equal(t, errors.Is(last, context.DeadlineExceeded), true)
}

func TestACancelledCallStops(t *testing.T) {
	ctx, cancel := context.WithCancel(t.Context())
	a := &api{answer: func(*http.Request) *http.Response { cancel(); return reply(503, "") }}
	_, err := newShop(t, a).Items.Get(ctx, "1")
	equal(t, err != nil, true)
	equal(t, len(a.calls), 1)
}
