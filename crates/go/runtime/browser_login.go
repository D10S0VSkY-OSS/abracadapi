package sdk

import (
	"cmp"
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"strconv"
	"strings"
	"sync"
	"time"
)

const (
	// patience is what a person takes at most to say yes.
	patience = 5 * time.Minute
	// sessionLife is how long a token serves when the server does not say it, in seconds.
	sessionLife = 300
	// sessionMargin has the last seconds, in which it is not used: it could expire on the way.
	sessionMargin = 30
	// longestAnswer is how much is read of an answer of the server of tokens.
	longestAnswer = 1 << 20
)

// BrowserLogin is how a person logs in with their browser, in a program that runs on their
// machine (OAuth authorization code with PKCE).
type BrowserLogin struct {
	// ClientID is what the API gave to your application. Without it, its variable is used.
	ClientID string
	// ClientSecret is only for an API that asks for it.
	ClientSecret string
	// Scopes are what the token is for.
	Scopes []string
	// RefreshToken is that of an earlier session. While it serves, there is no need for the
	// browser.
	RefreshToken string
	// Port of this machine that gets the answer, when the API only accepts one address:
	// http://127.0.0.1:PORT/callback. Any that is free by default.
	Port int
	// Params are more values for the page, such as audience.
	Params map[string]string
	// OpenPage shows the page in another way than opening the browser.
	OpenPage func(address string) error
	// BaseURL is another address for the API.
	BaseURL string
	// HTTPClient is for a proxy or other certificates.
	HTTPClient *http.Client
}

// BrowserSession has the token of a person, which is renewed while the server allows it.
type BrowserSession struct {
	client          *http.Client
	address         string
	id, secret      string
	lock            sync.Mutex
	token, renewing string
	end             time.Time
}

// Ask opens the page and waits until the person says yes, five minutes at most. Give the
// session to a client with WithTokenFunc(session.Token).
func (l BrowserLogin) Ask(ctx context.Context) (*BrowserSession, error) {
	ctx, cancel := context.WithTimeout(ctx, patience)
	defer cancel()
	places := knownPlaces
	id, secret := cmp.Or(l.ClientID, os.Getenv(places.id)), cmp.Or(l.ClientSecret, os.Getenv(places.secret))
	if id == "" {
		return nil, fmt.Errorf("the login needs ClientID, or the variable %s", places.id)
	}
	client := http.Client{Timeout: time.Minute}
	if l.HTTPClient != nil {
		client = *l.HTTPClient
	}
	// A code or a secret never follows a redirect to another host.
	client.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	page, address, err := places.find(ctx, &client, cmp.Or(l.BaseURL, places.base))
	if err != nil {
		return nil, err
	}
	session := &BrowserSession{
		client: &client, address: address.String(), id: id, secret: secret, renewing: l.RefreshToken,
	}
	// An old one that does not serve is not an error: the person logs in again.
	if _, err := session.Token(ctx); err == nil {
		return session, nil
	}
	session.renewing = ""
	listener, err := (&net.ListenConfig{}).Listen(ctx, "tcp4", "127.0.0.1:"+strconv.Itoa(l.Port))
	if err != nil {
		return nil, fmt.Errorf("the login cannot use the port: %w", err)
	}
	redirect := "http://" + listener.Addr().String() + "/callback"
	state, verifier := rand.Text()+rand.Text(), rand.Text()+rand.Text()
	challenge := sha256.Sum256([]byte(verifier))
	query := page.Query()
	query.Set("response_type", "code")
	query.Set("client_id", id)
	query.Set("redirect_uri", redirect)
	query.Set("state", state)
	query.Set("code_challenge", base64.RawURLEncoding.EncodeToString(challenge[:]))
	query.Set("code_challenge_method", "S256")
	if len(l.Scopes) > 0 {
		query.Set("scope", strings.Join(l.Scopes, " "))
	} else if places.discovery != "" {
		query.Set("scope", "openid")
	}
	for name, value := range l.Params {
		query.Set(name, value)
	}
	page.RawQuery = query.Encode()
	open := l.OpenPage
	if open == nil {
		open = openBrowser
	}
	code, err := waitForCode(ctx, listener, state, func() error { return open(page.String()) })
	if err != nil {
		return nil, err
	}
	err = session.ask(ctx, url.Values{
		"grant_type": {"authorization_code"}, "code": {code},
		"redirect_uri": {redirect}, "code_verifier": {verifier},
	})
	if err != nil {
		return nil, err
	}
	return session, nil
}

// Token gives the token, or a new one when it has ended.
func (s *BrowserSession) Token(ctx context.Context) (string, error) {
	s.lock.Lock()
	defer s.lock.Unlock()
	if time.Now().Before(s.end) {
		return s.token, nil
	}
	if s.renewing == "" {
		return "", fmt.Errorf("%w: the login has ended, log in again", ErrNotAuthenticated)
	}
	err := s.ask(ctx, url.Values{"grant_type": {"refresh_token"}, "refresh_token": {s.renewing}})
	return s.token, err
}

// RefreshToken is to log in again without the browser. Keep it where only the person can read
// it. It may change with each new token.
func (s *BrowserSession) RefreshToken() string {
	s.lock.Lock()
	defer s.lock.Unlock()
	return s.renewing
}

// ask changes a form for a token. The standard asks servers to take the secret in the
// header; some only take it in the body.
func (s *BrowserSession) ask(ctx context.Context, form url.Values) error {
	status, data, err := 0, []byte(nil), error(nil)
	if s.secret != "" {
		status, data, err = s.send(ctx, form, true)
	}
	if err == nil && (s.secret == "" || status >= 400 && status < 500) {
		form.Set("client_id", s.id)
		if s.secret != "" {
			form.Set("client_secret", s.secret)
		}
		status, data, err = s.send(ctx, form, false)
	}
	if err != nil {
		return err
	}
	var reply struct {
		Token   string          `json:"access_token"`
		Refresh string          `json:"refresh_token"`
		Life    json.RawMessage `json:"expires_in"`
		Error   string          `json:"error"`
	}
	if json.Unmarshal(data, &reply) != nil || reply.Token == "" {
		// The body is left out: it could hold a credential.
		reason := cmp.Or(reply.Error, "no token")
		return fmt.Errorf("%w: %s gave HTTP %d, %q", ErrNotAuthenticated, s.address, status, reason)
	}
	life := float64(sessionLife)
	if seconds, err := strconv.ParseFloat(plain(reply.Life), 64); err == nil && seconds > 0 {
		life = min(seconds, 1e9)
	}
	life = max(life-sessionMargin, 1)
	// Without the clock that stops while a laptop sleeps.
	s.end = time.Now().Round(0).Add(time.Duration(life * float64(time.Second)))
	// Some servers give the next one only when it changes.
	s.token, s.renewing = reply.Token, cmp.Or(reply.Refresh, s.renewing)
	return nil
}

func (s *BrowserSession) send(
	ctx context.Context, form url.Values, isInHeader bool,
) (int, []byte, error) {
	body := strings.NewReader(form.Encode())
	sent, err := http.NewRequestWithContext(ctx, http.MethodPost, s.address, body)
	if err != nil {
		return 0, nil, withoutAddress(err)
	}
	sent.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	sent.Header.Set("Accept", "application/json")
	if isInHeader {
		sent.SetBasicAuth(s.id, s.secret)
	}
	return readAnswer(s.client, sent)
}

func readAnswer(client *http.Client, sent *http.Request) (int, []byte, error) {
	got, err := client.Do(sent)
	if err != nil {
		return 0, nil, failure(sent.Context(), err)
	}
	defer func() { _ = got.Body.Close() }()
	data, err := io.ReadAll(io.LimitReader(got.Body, longestAnswer))
	return got.StatusCode, data, err
}
