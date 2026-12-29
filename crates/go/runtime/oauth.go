package sdk

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"
)

// How long a token serves when the server does not say it, and the last seconds in
// which it is not used, because it could expire on the way.
const (
	usualLife = 300 * time.Second
	margin    = 30 * time.Second
)

// grant changes an identifier and a secret for a token (OAuth client credentials).
type grant struct {
	id, secret, scopes, address string
	// lock has room for one: only one asks for a token, and the rest wait for it.
	lock  chan struct{}
	token string
	end   time.Time
}

// WithClientCredentials changes an identifier and a secret for a token when it is
// needed. A token of [WithToken] goes before.
func WithClientCredentials(id, secret string) Option {
	return withGrant(func(g *grant) { g.id, g.secret = id, secret })
}

// WithScopes asks for a token with these scopes.
func WithScopes(scopes ...string) Option {
	return withGrant(func(g *grant) { g.scopes = strings.Join(scopes, " ") })
}

// WithTokenURL changes the address that gives tokens.
func WithTokenURL(address string) Option {
	return withGrant(func(g *grant) { g.address = address })
}

func withGrant(change func(*grant)) Option {
	return func(s *settings) {
		if g, ok := s.tokens.(*grant); ok {
			change(g)
		}
	}
}

func (g *grant) prepare(s *settings, base *url.URL) (bool, error) {
	if s.credentials[0].secret != "" || g.id == "" || g.secret == "" {
		return false, nil
	}
	address, err := base.Parse(g.address)
	if err != nil {
		return false, fmt.Errorf("the token URL is not valid: %w", withoutAddress(err))
	}
	isLocal := map[string]bool{"localhost": true, "127.0.0.1": true, "::1": true}
	if address.Scheme != "https" && !isLocal[address.Hostname()] {
		return false, fmt.Errorf("%s: a secret is only sent over https", address.Redacted())
	}
	g.address, g.lock = address.String(), make(chan struct{}, 1)
	return true, nil
}

func (g *grant) credential(ctx context.Context, api *connection) (credential, error) {
	select {
	case g.lock <- struct{}{}:
	case <-ctx.Done():
		return credential{}, failure(ctx, ctx.Err())
	}
	defer func() { <-g.lock }()
	if g.token == "" || !time.Now().Before(g.end) {
		if err := g.renew(ctx, api); err != nil {
			return credential{}, err
		}
	}
	return credential{place: bearer, secret: g.token}, nil
}

func (g *grant) forget(refused string) bool {
	g.lock <- struct{}{}
	defer func() { <-g.lock }()
	if g.token == refused {
		g.token = ""
	}
	return true
}

// renew asks for a token. The standard asks servers to take the secret in the header;
// some only take it in the body.
func (g *grant) renew(ctx context.Context, api *connection) error {
	form := []pair{{"grant_type", "client_credentials"}}
	if g.scopes != "" {
		form = append(form, pair{"scope", g.scopes})
	}
	got, err := g.ask(ctx, api, form, true)
	if err == nil && got.StatusCode >= 400 && got.StatusCode < 500 {
		form = append(form, pair{"client_id", g.id}, pair{"client_secret", g.secret})
		got, err = g.ask(ctx, api, form, false)
	}
	if err != nil {
		return err
	}
	if _, err := checked(got, nil); err != nil {
		return fmt.Errorf("%w: %w", ErrNotAuthenticated, err)
	}
	var reply struct {
		Token string          `json:"access_token"`
		Life  json.RawMessage `json:"expires_in"`
	}
	if json.Unmarshal(got.data, &reply) != nil || reply.Token == "" {
		// The body is left out: it could hold a credential.
		return &UnexpectedReplyError{Err: errors.New("the server of tokens did not give one")}
	}
	life := usualLife
	if seconds, err := strconv.ParseFloat(plain(reply.Life), 64); err == nil && seconds > 0 {
		life = time.Duration(min(seconds, 1e9) * float64(time.Second))
	}
	g.token, g.end = reply.Token, time.Now().Add(max(life-margin, time.Second))
	return nil
}

func (g *grant) ask(
	ctx context.Context, api *connection, form []pair, isInHeader bool,
) (*answer, error) {
	body := strings.NewReader(encode(form))
	sent, err := http.NewRequestWithContext(ctx, http.MethodPost, g.address, body)
	if err != nil {
		return nil, withoutAddress(err)
	}
	sent.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	sent.Header.Set("Accept", "application/json")
	if isInHeader {
		sent.SetBasicAuth(g.id, g.secret)
	}
	return api.do(sent, false)
}
