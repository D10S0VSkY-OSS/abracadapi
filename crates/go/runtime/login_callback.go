package sdk

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"os/exec"
	"runtime"
	"time"
)

// browserPlaces is where the document says that a person logs in. The discovery gives the
// other two.
type browserPlaces struct {
	base, authorization, token, discovery string
	// id and secret are the variables that have them.
	id, secret string
}

// find gives the page for the person and the server of tokens.
func (p browserPlaces) find(
	ctx context.Context, client *http.Client, base string,
) (page, token *url.URL, err error) {
	if p.discovery != "" {
		address, err := safeAddress(base, p.discovery)
		if err != nil {
			return nil, nil, err
		}
		sent, err := http.NewRequestWithContext(ctx, http.MethodGet, address.String(), nil)
		if err != nil {
			return nil, nil, withoutAddress(err)
		}
		_, data, err := readAnswer(client, sent)
		if err != nil {
			return nil, nil, err
		}
		var found struct {
			Page  string `json:"authorization_endpoint"`
			Token string `json:"token_endpoint"`
		}
		if json.Unmarshal(data, &found) != nil || found.Page == "" || found.Token == "" {
			return nil, nil, fmt.Errorf("%s does not say where a person logs in", address)
		}
		p.authorization, p.token = found.Page, found.Token
	}
	if page, err = safeAddress(base, p.authorization); err != nil {
		return nil, nil, err
	}
	token, err = safeAddress(base, p.token)
	return page, token, err
}

// safeAddress refuses to send a code or a secret in the clear.
func safeAddress(base, text string) (*url.URL, error) {
	whole, err := url.Parse(base)
	if err != nil {
		return nil, fmt.Errorf("the base URL is not valid: %w", withoutAddress(err))
	}
	address, err := whole.Parse(text)
	if err != nil {
		return nil, fmt.Errorf("the address of the login is not valid: %w", withoutAddress(err))
	}
	isLocal := map[string]bool{"localhost": true, "127.0.0.1": true, "::1": true}
	if address.Scheme != "https" && (address.Scheme != "http" || !isLocal[address.Hostname()]) {
		return nil, fmt.Errorf("%s: a login is only done over https", address.Redacted())
	}
	return address, nil
}

// waitForCode gives the code that the browser brings. Other pages may call this port too,
// and they do not know the state.
func waitForCode(
	ctx context.Context, listener net.Listener, state string, open func() error,
) (string, error) {
	answers := make(chan url.Values, 1)
	server := &http.Server{ReadHeaderTimeout: 5 * time.Second}
	server.Handler = http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		given := r.URL.Query()
		if r.URL.Path != "/callback" || given.Get("state") != state {
			http.Error(w, "This page is only for a login.", http.StatusNotFound)
			return
		}
		text := "The login did not finish."
		if given.Get("code") != "" {
			text = "Done. You can close this page."
		}
		_, _ = io.WriteString(w, text)
		select {
		case answers <- given:
		default:
		}
	})
	go func() { _ = server.Serve(listener) }()
	defer func() {
		// The page has to arrive before the server ends.
		ending, cancel := context.WithTimeout(context.WithoutCancel(ctx), time.Second)
		defer cancel()
		_ = server.Shutdown(ending)
	}()
	if err := open(); err != nil {
		return "", fmt.Errorf("the page of the login cannot be opened, show it with OpenPage: %w", err)
	}
	select {
	case given := <-answers:
		if code := given.Get("code"); code != "" {
			return code, nil
		}
		reason := cmp.Or(given.Get("error_description"), given.Get("error"))
		return "", fmt.Errorf("%w: the login was refused, %q", ErrNotAuthenticated, reason)
	case <-ctx.Done():
		return "", errors.Join(errors.New("nobody finished the login"), ctx.Err())
	}
}

func openBrowser(address string) error {
	name, arguments := "xdg-open", []string{address}
	switch runtime.GOOS {
	case "darwin":
		name = "open"
	case "windows":
		name, arguments = "rundll32", []string{"url.dll,FileProtocolHandler", address}
	}
	command := exec.Command(name, arguments...)
	if err := command.Start(); err != nil {
		return err
	}
	go func() { _ = command.Wait() }()
	return nil
}
