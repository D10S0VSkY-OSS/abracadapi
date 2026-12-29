package tests

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"testing"
	"testing/synctest"
	"time"

	"bank"
)

// bankAPI gives tokens t1, t2… and refuses the ones that it was told to forget.
type bankAPI struct {
	lock      sync.Mutex
	onlyBody  bool
	given     int
	forgotten string
	asked     []*http.Request
	forms     []url.Values
	calls     []*http.Request
}

func (b *bankAPI) RoundTrip(request *http.Request) (*http.Response, error) {
	b.lock.Lock()
	defer b.lock.Unlock()
	if request.URL.Path != "/oauth/token" {
		b.calls = append(b.calls, request)
		token := request.Header.Get("Authorization")
		if token != "" && strings.Contains(b.forgotten, token) {
			return reply(401, ""), nil
		}
		if strings.HasSuffix(request.URL.Path, "/rates") {
			return reply(200, "[1.5]"), nil
		}
		return reply(200, `{"name": "Ada"}`), nil
	}
	check := request.ParseForm()
	b.asked, b.forms = append(b.asked, request), append(b.forms, request.PostForm)
	if b.onlyBody && request.Header.Get("Authorization") != "" {
		return reply(401, `{"error": "invalid_client"}`), check
	}
	b.given++
	return reply(200, fmt.Sprintf(`{"access_token": "t%d", "expires_in": 3600}`, b.given)), check
}

func (b *bankAPI) client(t *testing.T, options ...bank.Option) *bank.Client {
	t.Helper()
	client, err := bank.New(append(options, bank.WithHTTPClient(&http.Client{Transport: b}))...)
	check(t, err)
	return client
}

func (b *bankAPI) sent() string {
	var all []string
	for _, call := range b.calls {
		all = append(all, call.Header.Get("Authorization"))
	}
	return strings.Join(all, ", ")
}

func getMe(t *testing.T, client *bank.Client) {
	t.Helper()
	me, err := client.Accounts.GetMe(t.Context())
	check(t, err)
	equal(t, *me.Name, "Ada")
}

var identity = bank.WithClientCredentials("me", "s3cret")

func TestAClientIDIsChangedForATokenOnce(t *testing.T) {
	b := &bankAPI{}
	client := b.client(t, identity, bank.WithScopes("read"))
	getMe(t, client)
	getMe(t, client)
	equal(t, b.sent(), "Bearer t1, Bearer t1")
	equal(t, b.asked[0].URL.String(), "https://bank.test/oauth/token")
	equal(t, b.forms[0].Encode(), "grant_type=client_credentials&scope=read")
	id, secret, _ := b.asked[0].BasicAuth()
	equal(t, id+secret, "mes3cret")
}

func TestAServerThatOnlyTakesTheSecretInTheBody(t *testing.T) {
	b := &bankAPI{onlyBody: true}
	getMe(t, b.client(t, identity))
	equal(t, b.forms[1].Get("client_secret"), "s3cret")
	equal(t, b.sent(), "Bearer t1")
}

func TestALostTokenIsAskedForOneMoreTime(t *testing.T) {
	b := &bankAPI{}
	client := b.client(t, identity)
	getMe(t, client)
	b.forgotten = "Bearer t1"
	getMe(t, client)
	equal(t, b.sent(), "Bearer t1, Bearer t1, Bearer t2")
	b.forgotten = "Bearer t2, Bearer t3"
	_, err := client.Accounts.GetMe(t.Context())
	equal(t, errors.Is(err, bank.ErrNotAuthenticated), true)
	equal(t, len(b.asked), 3)
}

func TestAnExpiredTokenIsNotUsed(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		b := &bankAPI{}
		client := b.client(t, identity)
		getMe(t, client)
		time.Sleep(3569 * time.Second)
		getMe(t, client)
		time.Sleep(2 * time.Second)
		getMe(t, client)
		equal(t, b.sent(), "Bearer t1, Bearer t1, Bearer t2")
	})
}

func TestASecretIsOnlySentOverHTTPS(t *testing.T) {
	_, err := bank.New(identity, bank.WithTokenURL("http://bank.test/token"))
	equal(t, err != nil && strings.Contains(err.Error(), "https"), true)
	_, err = bank.New(identity, bank.WithTokenURL("http://localhost/token"))
	check(t, err)
}

func TestSeveralCredentialsGoTogether(t *testing.T) {
	b := &bankAPI{}
	client := b.client(t, bank.WithToken("jwt"), bank.WithAppKey("k"), bank.WithPerson("ada:pw"))
	_, err := client.Accounts.ListRates(t.Context())
	check(t, err)
	equal(t, b.calls[0].URL.RawQuery, "key=k")
	getMe(t, b.client(t, bank.WithPerson("ada:pw")))
	equal(t, b.sent(), "Bearer jwt, Basic YWRhOnB3")
}

func TestTheWordBearerIsNotRepeated(t *testing.T) {
	b := &bankAPI{}
	getMe(t, b.client(t, bank.WithToken("bearer jwt")))
	equal(t, b.sent(), "Bearer jwt")
}

func TestCredentialsComeFromVariables(t *testing.T) {
	b := &bankAPI{}
	t.Setenv("BANK_APP_KEY", "k")
	t.Setenv("BANK_CLIENT_ID", "me")
	t.Setenv("BANK_CLIENT_SECRET", "s3cret")
	getMe(t, b.client(t))
	equal(t, b.calls[0].URL.RawQuery, "key=k")
	t.Setenv("BANK_TOKEN", "own")
	getMe(t, b.client(t))
	equal(t, b.sent(), "Bearer t1, Bearer own")
}

func TestATokenMayBeAFunction(t *testing.T) {
	b, count := &bankAPI{}, 0
	client := b.client(t, bank.WithTokenFunc(func(context.Context) (string, error) {
		count++
		return fmt.Sprint(count), nil
	}))
	getMe(t, client)
	getMe(t, client)
	equal(t, b.sent(), "Bearer 1, Bearer 2")
}

func TestManyCallsAskForOneToken(t *testing.T) {
	b := &bankAPI{}
	client := b.client(t, identity)
	var all sync.WaitGroup
	for range 20 {
		all.Go(func() { getMe(t, client) })
	}
	all.Wait()
	b.forgotten = "Bearer t1"
	for range 20 {
		all.Go(func() { getMe(t, client) })
	}
	all.Wait()
	equal(t, len(b.asked), 2)
}

func TestErrorsDoNotShowTheCredential(t *testing.T) {
	client, err := bank.New(
		bank.WithToken("tok\n3n"), bank.WithAppKey("k3y"), bank.WithMaxRetries(0),
		bank.WithBaseURL("http://127.0.0.1:1"),
	)
	check(t, err)
	_, err = client.Accounts.GetMe(t.Context())
	for _, secret := range []string{"3n", "k3y"} {
		if text := fmt.Sprintf("%v %+v", err, client); strings.Contains(text, secret) {
			t.Error(text)
		}
	}
}
