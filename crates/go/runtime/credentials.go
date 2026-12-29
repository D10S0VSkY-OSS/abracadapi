package sdk

import (
	"context"
	"encoding/base64"
	"net/url"
	"strings"
)

type place int

const (
	bearer place = iota
	basic
	inHeader
	inQuery
	inCookie
	inSignature
)

// credential is a secret, where it goes, and the name that it has there.
type credential struct {
	place  place
	name   string
	secret string
}

// tokenSource gives a credential that changes.
type tokenSource interface {
	// prepare says whether it can be used with these settings.
	prepare(s *settings, base *url.URL) (bool, error)
	// credential returns one for the next request.
	credential(ctx context.Context, api *connection) (credential, error)
	// forget says whether asking again may give another one than the refused.
	forget(refused string) bool
}

type tokenFunc func(context.Context) (string, error)

func (f tokenFunc) prepare(*settings, *url.URL) (bool, error) { return true, nil }

func (f tokenFunc) credential(ctx context.Context, api *connection) (credential, error) {
	token, err := f(ctx)
	fresh := api.credentials[0]
	fresh.secret = token
	return fresh, err
}

func (f tokenFunc) forget(string) bool { return false }

// header is the name and the value of a credential that goes in a header.
func (c credential) header() (string, string) {
	switch c.place {
	case bearer:
		// Some documents ask for the word too, so people paste it.
		const word = "Bearer "
		token := c.secret
		if len(token) >= len(word) && strings.EqualFold(token[:len(word)], word) {
			token = token[len(word):]
		}
		return "Authorization", word + token
	case basic:
		text := c.secret
		if !strings.Contains(text, ":") {
			text += ":"
		}
		return "Authorization", "Basic " + base64.StdEncoding.EncodeToString([]byte(text))
	default:
		return c.name, c.secret
	}
}
