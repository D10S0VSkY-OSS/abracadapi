package tests

import (
	"reflect"
	"testing"

	"evil"
)

// The text of the document stays as text: its operation can be called as any other.
func TestTheTextOfTheDocumentStaysAsText(t *testing.T) {
	a := always(200, `{"+1": 3, "-1": 4, "__init__": "a", "日本": "b", "ID": "c", "x: int = evil()\n": "d"}`)
	client, err := evil.New(evil.WithBaseURL("https://x.test"), evil.WithHTTPClient(a.client()))
	check(t, err)
	equal(t, reflect.TypeOf(client.Evil).NumMethod(), 1)
	answer, err := client.Evil.XSelf(t.Context(), "1", "2", "3", evil.EvilXSelfParams{
		ID:       evil.Some("4"),
		Call:     evil.Some("5"),
		XIntEvil: evil.Some(evil.EvilXSelfXIntEvilEvil),
	})
	check(t, err)
	equal(t, a.calls[0].URL.Path, `/a/1/2/3/"{evil()}\`)
	equal(t, a.calls[0].URL.RawQuery, "call=5")
	equal(t, a.bodies[0], `{"id":"4","x: int = evil()\n":"\"] + evil()"}`)
	equal(t, *answer.Plus1+*answer.Minus1, 7)
	equal(t, *answer.X日本+*answer.ID2, "bc")
	equal(t, string(answer.Extra["x: int = evil()\n"]), `"d"`)
}
