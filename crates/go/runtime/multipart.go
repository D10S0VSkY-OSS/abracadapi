package sdk

import (
	"bytes"
	"encoding/json"
	"io"
	"maps"
	"mime"
	"mime/multipart"
	"net/textproto"
	"path"
	"slices"
	"strings"
)

type part struct {
	name  string
	value any
}

// Multipart sends each field, or file, as a part.
func (r *request) Multipart(parts ...part) {
	var data bytes.Buffer
	form := multipart.NewWriter(&data)
	for _, one := range parts {
		if value, ok := given(one.value); ok {
			r.failIf(writePart(form, one.name, value))
		}
	}
	if data.Len() == 0 {
		return
	}
	r.failIf(form.Close())
	r.contentType, r.body = form.FormDataContentType(), data.Bytes()
}

func (r *request) failIf(err error) {
	if err != nil {
		r.fail(err)
	}
}

// MultipartBody sends a body that has no list of fields. Some documents describe only
// the file, without the name of its field.
func (r *request) MultipartBody(body any) {
	value, ok := given(body)
	if !ok {
		return
	}
	object, isObject := value.(map[string]any)
	if !isObject {
		r.Multipart(part{"file", value})
		return
	}
	var parts []part
	for _, name := range slices.Sorted(maps.Keys(object)) {
		parts = append(parts, part{name, object[name]})
	}
	r.Multipart(parts...)
}

func writePart(form *multipart.Writer, name string, value any) error {
	switch value := value.(type) {
	case Upload:
		return writeFile(form, name, value)
	case []Upload:
		for _, file := range value {
			if err := writeFile(form, name, file); err != nil {
				return err
			}
		}
		return nil
	}
	data, err := json.Marshal(value)
	if err != nil {
		return err
	}
	for _, one := range nested(nil, name, data) {
		field, err := form.CreatePart(textproto.MIMEHeader{
			"Content-Disposition": {`form-data; name="` + quoted(one.name) + `"`},
		})
		if err != nil {
			return err
		}
		if _, err := io.WriteString(field, one.value); err != nil {
			return err
		}
	}
	return nil
}

func writeFile(form *multipart.Writer, name string, file Upload) error {
	title := file.Name
	if title == "" {
		title = name
	}
	kind := mime.TypeByExtension(path.Ext(title))
	if kind == "" {
		kind = "application/octet-stream"
	}
	field, err := form.CreatePart(textproto.MIMEHeader{
		"Content-Disposition": {
			`form-data; name="` + quoted(name) + `"; filename="` + quoted(title) + `"`,
		},
		"Content-Type": {kind},
	})
	if err != nil || file.Content == nil {
		return err
	}
	_, err = io.Copy(field, file.Content)
	return err
}

func quoted(name string) string {
	return strings.NewReplacer(`\`, `\\`, `"`, `\"`, "\r", "%0D", "\n", "%0A").Replace(name)
}
