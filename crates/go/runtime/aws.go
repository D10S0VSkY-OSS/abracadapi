package sdk

import (
	"cmp"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"maps"
	"net/http"
	"net/url"
	"os"
	"regexp"
	"slices"
	"strings"
	"time"
)

var awsRegion = regexp.MustCompile(`^[a-z]+(-[a-z]+)+-\d+$`)

// signAWS writes the signature that AWS asks for, in its version 4. The secret is
// KEY_ID:SECRET, with :SESSION_TOKEN when there is one. Without it, the variables of AWS
// are used, and without them the request goes as it is.
func signAWS(sent *http.Request, body []byte, service, secret string, now time.Time) error {
	id, key, token := os.Getenv("AWS_ACCESS_KEY_ID"), os.Getenv("AWS_SECRET_ACCESS_KEY"),
		os.Getenv("AWS_SESSION_TOKEN")
	if secret != "" {
		parts := append(strings.SplitN(secret, ":", 3), "", "")
		id, key, token = parts[0], parts[1], parts[2]
		if key == "" {
			return errors.New("a credential of AWS is KEY_ID:SECRET, with :SESSION_TOKEN if it has one")
		}
	}
	if id == "" || key == "" || sent.Header.Get("Authorization") != "" {
		return nil
	}
	payload, moment := awsHash(body), now.UTC().Format("20060102T150405Z")
	sent.Header.Set("X-Amz-Date", moment)
	if token != "" {
		sent.Header.Set("X-Amz-Security-Token", token)
	}
	if service == "s3" {
		sent.Header.Set("X-Amz-Content-Sha256", payload)
	}
	// What is sent is what is signed.
	sent.URL.RawQuery = awsQuery(sent.URL.Query())
	names, text := awsSummary(sent, service, payload)
	steps := []string{moment[:8], regionOf(sent.URL.Hostname()), service, "aws4_request"}
	scope := strings.Join(steps, "/")
	text = strings.Join([]string{"AWS4-HMAC-SHA256", moment, scope, awsHash([]byte(text))}, "\n")
	code := []byte("AWS4" + key)
	for _, step := range append(steps, text) {
		sum := hmac.New(sha256.New, code)
		sum.Write([]byte(step))
		code = sum.Sum(nil)
	}
	sent.Header.Set("Authorization", "AWS4-HMAC-SHA256 Credential="+id+"/"+scope+
		", SignedHeaders="+names+", Signature="+hex.EncodeToString(code))
	return nil
}

// awsSummary is the request as text, after the names of the headers that it has.
func awsSummary(sent *http.Request, service, payload string) (string, string) {
	signed := map[string]string{"host": sent.URL.Host}
	for name, values := range sent.Header {
		name = strings.ToLower(name)
		if name == "content-type" || strings.HasPrefix(name, "x-amz-") {
			signed[name] = strings.Join(strings.Fields(strings.Join(values, ",")), " ")
		}
	}
	names, lines := slices.Sorted(maps.Keys(signed)), ""
	for _, name := range names {
		lines += name + ":" + signed[name] + "\n"
	}
	path, kept := cmp.Or(sent.URL.EscapedPath(), "/"), "/"
	if service == "s3" {
		// Everywhere else the path is written twice.
		kept = "/%"
	}
	list := strings.Join(names, ";")
	return list, strings.Join([]string{
		sent.Method, awsEncode(path, kept), sent.URL.RawQuery, lines, list, payload,
	}, "\n")
}

// regionOf is the one in the address, or that of the person. The addresses of AWS without
// one are global.
func regionOf(host string) string {
	for label := range strings.SplitSeq(host, ".") {
		if awsRegion.MatchString(label) {
			return label
		}
	}
	for _, name := range []string{"AWS_REGION", "AWS_DEFAULT_REGION"} {
		if given := os.Getenv(name); given != "" && !strings.HasSuffix(host, ".amazonaws.com") {
			return given
		}
	}
	return "us-east-1"
}

func awsQuery(query url.Values) string {
	var all []string
	for name, values := range query {
		for _, value := range values {
			all = append(all, awsEncode(name, "")+"\x00"+awsEncode(value, ""))
		}
	}
	// By name and then by value: `=` goes after `-`, and would change the order.
	slices.Sort(all)
	return strings.ReplaceAll(strings.Join(all, "&"), "\x00", "=")
}

func awsEncode(text, kept string) string {
	const digits = "0123456789ABCDEF"
	var out strings.Builder
	for _, one := range []byte(text) {
		isLetter := one >= 'a' && one <= 'z' || one >= 'A' && one <= 'Z' || one >= '0' && one <= '9'
		if isLetter || strings.IndexByte("-_.~"+kept, one) >= 0 {
			out.WriteByte(one)
		} else {
			out.Write([]byte{'%', digits[one>>4], digits[one&15]})
		}
	}
	return out.String()
}

func awsHash(data []byte) string {
	sum := sha256.Sum256(data)
	return hex.EncodeToString(sum[:])
}
