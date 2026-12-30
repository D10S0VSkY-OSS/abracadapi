package tests

import (
	"context"
	"io"
	"net/http"
	"net/url"
	"strings"
	"testing"
	"time"

	"club"
)

// person opens the page and answers it, as a browser would.
type person struct {
	given url.Values
	page  *url.URL
	texts []string
}

func (p *person) open(address string) error {
	page, err := url.Parse(address)
	if err != nil {
		return err
	}
	p.page = page
	given := url.Values{"state": {page.Query().Get("state")}}
	for name, all := range p.given {
		given[name] = all
	}
	// A page that guesses the port does not know the state.
	for _, query := range []url.Values{{"code": {"evil"}, "state": {"guess"}}, given} {
		got, err := http.Get(page.Query().Get("redirect_uri") + "?" + query.Encode())
		if err != nil {
			return err
		}
		text, err := io.ReadAll(got.Body)
		if err != nil {
			return err
		}
		p.texts = append(p.texts, got.Status+" "+string(text))
	}
	return nil
}

// tokens is the API and its server of tokens.
func tokens(answers ...*http.Response) *api {
	return &api{answer: func(request *http.Request) *http.Response {
		if request.URL.Path != "/token" {
			return reply(200, "[]")
		}
		first := answers[0]
		answers = answers[1:]
		return first
	}}
}

func form(t *testing.T, body string) url.Values {
	t.Helper()
	found, err := url.ParseQuery(body)
	check(t, err)
	return found
}

func TestBrowserLogin(t *testing.T) {
	ctx := context.Background()
	server := tokens(
		reply(200, `{"access_token":"one","expires_in":1,"refresh_token":"again"}`),
		reply(200, `{"access_token":"two","expires_in":"3600"}`),
	)
	who := &person{given: url.Values{"code": {"yes"}}}
	session, err := club.BrowserLogin{
		ClientID: "me", Scopes: []string{"read", "write"}, Params: map[string]string{"audience": "x"},
		OpenPage: who.open, HTTPClient: server.client(),
	}.Ask(ctx)
	check(t, err)
	query := who.page.Query()
	equal(t, who.page.Host+who.page.Path, "club.test/authorize")
	equal(t, query.Get("theme")+" "+query.Get("scope")+" "+query.Get("audience"), "dark read write x")
	equal(t, strings.HasPrefix(who.texts[0], "404"), true)
	equal(t, who.texts[1], "200 OK Done. You can close this page.")
	first := form(t, server.bodies[0])
	equal(t, first.Get("code")+" "+first.Get("client_id"), "yes me")
	equal(t, len(first.Get("code_verifier")) >= 43, true)

	// The first token ends in a second.
	time.Sleep(1010 * time.Millisecond)
	client, err := club.New(club.WithTokenFunc(session.Token), club.WithHTTPClient(server.client()))
	check(t, err)
	for range 2 {
		_, err = client.Chat.Completions.List(ctx)
		check(t, err)
	}
	equal(t, server.bodies[1], "client_id=me&grant_type=refresh_token&refresh_token=again")
	equal(t, server.calls[3].Header.Get("Authorization"), "Bearer two")
	equal(t, len(server.calls), 4)
	equal(t, session.RefreshToken(), "again")
}

func TestBrowserLoginWithAnEarlierSession(t *testing.T) {
	server := tokens(reply(401, ""), reply(200, `{"access_token":"two","refresh_token":"next"}`))
	session, err := club.BrowserLogin{
		ClientID: "me", ClientSecret: "mine", RefreshToken: "old", HTTPClient: server.client(),
	}.Ask(context.Background())
	check(t, err)
	token, err := session.Token(context.Background())
	check(t, err)
	equal(t, token+" "+session.RefreshToken(), "two next")
	// First in the header, and then in the body.
	_, secret, _ := server.calls[0].BasicAuth()
	equal(t, secret, "mine")
	equal(t, form(t, server.bodies[1]).Get("client_secret"), "mine")
}

func TestBrowserLoginThatFails(t *testing.T) {
	t.Setenv("CLUB_CLIENT_ID", "")
	who := &person{given: url.Values{"error": {"no"}, "error_description": {"not today"}}}
	late, cancel := context.WithTimeout(context.Background(), 20*time.Millisecond)
	defer cancel()
	for text, one := range map[string]struct {
		login club.BrowserLogin
		ctx   context.Context
	}{
		"not today":            {club.BrowserLogin{ClientID: "me", OpenPage: who.open}, context.Background()},
		"CLUB_CLIENT_ID":       {club.BrowserLogin{}, context.Background()},
		"only done over https": {club.BrowserLogin{ClientID: "me", BaseURL: "http://club.test"}, context.Background()},
		"nobody finished": {
			club.BrowserLogin{ClientID: "me", OpenPage: func(string) error { return nil }}, late,
		},
	} {
		_, err := one.login.Ask(one.ctx)
		if err == nil || !strings.Contains(err.Error(), text) {
			t.Errorf("got %v, want %q", err, text)
		}
	}
}

func TestGroupsInsideGroups(t *testing.T) {
	server := always(200, "[]")
	client, err := club.New(club.WithToken("t"), club.WithHTTPClient(server.client()))
	check(t, err)
	_, err = client.Admin.Staff.People.Roles2.List(context.Background(), "1")
	check(t, err)
	equal(t, server.calls[0].URL.Path, "/api/people/1/roles")
}
