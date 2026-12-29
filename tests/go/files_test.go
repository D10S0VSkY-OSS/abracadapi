package tests

import (
	"context"
	"strings"
	"testing"

	"files"
)

func TestAWSSignsEachRequest(t *testing.T) {
	t.Setenv("AWS_ACCESS_KEY_ID", "env")
	t.Setenv("AWS_SECRET_ACCESS_KEY", "key")
	t.Setenv("AWS_SESSION_TOKEN", "")
	t.Setenv("FILES_TOKEN", "")
	for token, id := range map[string]string{"": "env", "me:key:session": "me"} {
		server := always(200, `{"name":"a"}`)
		client, err := files.New(files.WithToken(token), files.WithHTTPClient(server.client()))
		check(t, err)
		_, err = client.Files.Read(context.Background(), "box", "a b")
		check(t, err)
		sent := server.calls[0]
		equal(t, sent.URL.String(), "https://s3.eu-west-1.amazonaws.com/box/a%20b")
		start := "AWS4-HMAC-SHA256 Credential=" + id + "/" + sent.Header.Get("X-Amz-Date")[:8]
		signature := sent.Header.Get("Authorization")
		equal(t, strings.HasPrefix(signature, start+"/eu-west-1/s3/aws4_request"), true)
		equal(t, sent.Header.Get("X-Amz-Security-Token") != "", id == "me")
	}
	client, err := files.New(files.WithToken("alone"))
	check(t, err)
	_, err = client.Files.Read(context.Background(), "box", "a")
	equal(t, err != nil && strings.Contains(err.Error(), "KEY_ID:SECRET"), true)
}
