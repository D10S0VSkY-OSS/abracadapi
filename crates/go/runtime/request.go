package sdk

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/url"
	"strings"
)

// request is one operation with its values. The first value that cannot be written
// stays in err, and then nothing is sent.
type request struct {
	api         *connection
	method      string
	path        string
	query       []pair
	headers     []pair
	cookies     []pair
	contentType string
	body        []byte
	// key is the header that lets the API know a call that it has already done.
	key string
	// url is the whole address, for the next page of a list.
	url      *url.URL
	isStream bool
	err      error
}

type pair struct{ name, value string }

func (c *connection) request(method, path string) *request {
	return &request{api: c, method: method, path: path}
}

func (r *request) fail(err error) {
	if r.err == nil {
		r.err = err
	}
}

// Path puts a value in the place of {name}. It cannot add other segments or go up.
func (r *request) Path(name string, value any) {
	found, err := pairs(name, value, comma)
	if err != nil {
		r.fail(err)
		return
	}
	text := ""
	if len(found) > 0 {
		text = found[0].value
	}
	if text == "" || text == "." || text == ".." {
		r.fail(fmt.Errorf("%s: %q is not valid inside a path", name, text))
		return
	}
	r.path = strings.ReplaceAll(r.path, "{"+name+"}", url.PathEscape(text))
}

// Query adds a parameter, unless it was not given.
func (r *request) Query(name string, value any, style style) {
	r.add(&r.query, name, value, style)
}

// Header adds a header, unless it was not given.
func (r *request) Header(name string, value any, style style) {
	r.add(&r.headers, name, value, style)
}

// Cookie adds a cookie, unless it was not given.
func (r *request) Cookie(name string, value any, style style) {
	r.add(&r.cookies, name, value, style)
}

func (r *request) add(to *[]pair, name string, value any, style style) {
	found, err := pairs(name, value, style)
	if err != nil {
		r.fail(err)
	}
	*to = append(*to, found...)
}

// JSON sends the value as JSON.
func (r *request) JSON(contentType string, body any) {
	if _, ok := given(body); !ok {
		return
	}
	data, err := json.Marshal(body)
	if err != nil {
		r.fail(err)
	}
	r.contentType, r.body = contentType, data
}

// Form sends the fields of the value as a form, or a text as it comes.
func (r *request) Form(contentType string, body any) {
	if _, ok := given(body); !ok {
		return
	}
	data, err := json.Marshal(body)
	if err != nil {
		r.fail(err)
		return
	}
	text := plain(data)
	if len(data) > 0 && data[0] == '{' {
		text = encode(fields(data))
	}
	r.contentType, r.body = contentType, []byte(text)
}

// Raw sends what the reader has. shortcut: bodies are held in memory to be able to
// send them again; stream them when files larger than the memory matter.
func (r *request) Raw(contentType string, body io.Reader) {
	if body == nil {
		return
	}
	data, err := io.ReadAll(body)
	if err != nil {
		r.fail(err)
	}
	r.contentType, r.body = contentType, data
}

// OmitEmptyBody sends no body when no field of an optional one was given.
func (r *request) OmitEmptyBody() {
	if len(r.body) == 0 || string(r.body) == "{}" {
		r.contentType, r.body = "", nil
	}
}

// address is where the request goes, with the query of the address, except what the
// request changes.
func (r *request) address(added []pair) (*url.URL, error) {
	address := r.url
	if address == nil {
		parsed, err := url.Parse(r.api.base + r.path)
		if err != nil {
			return nil, withoutAddress(err)
		}
		address = parsed
	}
	if len(added) == 0 {
		return address, nil
	}
	isNew := make(map[string]bool, len(added))
	for _, one := range added {
		isNew[one.name] = true
	}
	var kept []string
	for piece := range strings.SplitSeq(address.RawQuery, "&") {
		name, _, _ := strings.Cut(piece, "=")
		if name, err := url.QueryUnescape(name); err == nil && name != "" && !isNew[name] {
			kept = append(kept, piece)
		}
	}
	changed := *address
	changed.RawQuery = strings.Join(append(kept, encode(added)), "&")
	return &changed, nil
}

// withoutAddress takes out the address of an error, because it may carry a credential.
func withoutAddress(err error) error {
	var wrapped *url.Error
	if errors.As(err, &wrapped) {
		return wrapped.Err
	}
	return err
}
