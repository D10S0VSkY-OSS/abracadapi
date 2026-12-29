// It is copied inside the SDK of `files.yaml`: the signature is not exported.
package files

import (
	"encoding/json"
	"net/http"
	"os"
	"strings"
	"testing"
	"time"
)

// The signatures of aws.json are made by botocore, the library of AWS.
func TestSignsAsTheLibraryOfAWS(t *testing.T) {
	text, err := os.ReadFile("../../../crates/cli/tests/data/aws.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		Method, URL, Service, Secret, Body, Authorization string
		Headers                                           map[string]string
	}
	if err := json.Unmarshal(text, &cases); err != nil || len(cases) == 0 {
		t.Fatal("no cases", err)
	}
	now := time.Date(2026, 1, 2, 3, 4, 5, 0, time.UTC)
	for _, one := range cases {
		sent, err := http.NewRequest(one.Method, one.URL, strings.NewReader(one.Body))
		if err != nil {
			t.Fatal(err)
		}
		for name, value := range one.Headers {
			sent.Header.Set(name, value)
		}
		if err := signAWS(sent, []byte(one.Body), one.Service, one.Secret, now); err != nil {
			t.Fatal(err)
		}
		if got := sent.Header.Get("Authorization"); got != one.Authorization {
			t.Errorf("%s: got %s, want %s", one.URL, got, one.Authorization)
		}
	}
}
