package tests

import (
	"errors"
	"net/http"
	"strings"
	"testing"
	"time"

	"more"
)

func newMore(t *testing.T, a *api) *more.Client {
	t.Helper()
	client, err := more.New(more.WithBaseURL("https://more.test"), more.WithHTTPClient(a.client()))
	check(t, err)
	return client
}

func TestAnAddressIsNeeded(t *testing.T) {
	_, err := more.New()
	equal(t, err != nil && strings.Contains(err.Error(), "WithBaseURL"), true)
}

func TestACursorGoesAfterTheLastItem(t *testing.T) {
	a := &api{answer: func(request *http.Request) *http.Response {
		if request.URL.Query().Get("starting_after") == "p1" {
			return reply(200, `{"data": ["Rex", null], "has_more": false}`)
		}
		return reply(200, `{"data": [{"id": "p1", "kind": "cat", "name": "Tom"}], "has_more": true}`)
	}}
	page, err := newMore(t, a).Pets.List(t.Context(), more.PetsListParams{
		Type:  more.Some([]more.Mode{more.ModeA, "new"}),
		XSize: more.Some(more.SizeMinus1),
		Day:   more.Some("2026-01-02"),
	})
	check(t, err)
	var pets []*more.Pet
	for pet, err := range page.All(t.Context()) {
		check(t, err)
		pets = append(pets, pet)
	}
	equal(t, len(pets), 3)
	equal(t, a.calls[0].URL.RawQuery, "type=a%7Cnew")
	equal(t, a.calls[1].Header.Get("X-Size")+a.calls[1].Header.Get("Cookie"), "-1day=2026-01-02")
	cat, err := pets[0].AsCat()
	check(t, err)
	equal(t, cat.Name, "Tom")
	_, err = pets[0].AsDog()
	equal(t, err != nil, true)
	name, err := pets[1].AsString()
	check(t, err)
	equal(t, name, "Rex")
	equal(t, pets[2], nil)
}

func TestAPageWithoutIDsDoesNotEndInSilence(t *testing.T) {
	a := always(200, `{"data": ["Rex"], "has_more": true}`)
	_, err := newMore(t, a).Pets.List(t.Context(), more.PetsListParams{})
	var unexpected *more.UnexpectedReplyError
	equal(t, errors.As(err, &unexpected), true)
}

func TestBodies(t *testing.T) {
	a := always(200, `{"client": "a"}`)
	client := newMore(t, a)
	_, err := client.Pets.Create(t.Context(), more.PetsCreateParams{})
	check(t, err)
	equal(t, a.bodies[0]+a.calls[0].Header.Get("Content-Type"), "")
	dog := more.PetFromDog(more.DogParam{Kind: more.DogKindDog, Name: "Rex"})
	made, err := client.Pets.Create(t.Context(), more.PetsCreateParams{
		Pet: more.Some(dog), AB: more.Some[int64](1), N: more.Some("x"),
	})
	check(t, err)
	equal(t, made.Client, "a")
	equal(t, a.bodies[1], `{"pet":{"kind":"dog","name":"Rex"},"a,b":1,"-":"x"}`)
	equal(t, a.calls[1].Header.Get("Content-Type"), "application/merge-patch+json")

	day := time.Date(2026, 1, 2, 0, 0, 0, 0, time.UTC)
	kind := more.IntOrStringFromInt(3)
	text, err := client.Pets.Replace(t.Context(), kind, day, more.PetsReplaceParams{
		Pet:   &dog,
		Sizes: []more.PetsReplaceSizesItemParam{{A: more.Some[int64](1)}, {}},
	})
	check(t, err)
	equal(t, text, `{"client": "a"}`)
	equal(t, a.calls[2].URL.Path, "/pets/3/2026-01-02T00:00:00Z")
	equal(t, a.bodies[2], "pet%5Bkind%5D=dog&pet%5Bname%5D=Rex&sizes%5B0%5D%5Ba%5D=1")
}

func TestABodyThatIsOnlyAFileATextOrAList(t *testing.T) {
	a := always(200, "[]")
	files := newMore(t, a).FilesLinux
	png := strings.NewReader("PNG")
	data, err := files.Raw(t.Context(), more.FilesLinuxRawParams{Body: png})
	check(t, err)
	equal(t, string(data)+a.bodies[0]+a.calls[0].Header.Get("Content-Type"), "[]PNGimage/png")
	check(t, files.File(t.Context(), more.FilesLinuxFileParams{Body: more.Upload{Content: strings.NewReader("PNG")}}))
	equal(t, strings.Contains(a.bodies[1], `name="file"; filename="file"`), true)
	check(t, files.Text(t.Context(), more.FilesLinuxTextParams{Body: "a=1"}))
	equal(t, a.bodies[2], "a=1")
	_, err = files.Tree(t.Context(), more.FilesLinuxTreeParams{
		Body: more.Some(more.Tree{{}, {{}}}), Deep: more.Some[int64](2),
	})
	check(t, err)
	equal(t, a.bodies[3]+a.calls[3].URL.RequestURI(), "[[],[[]]]/tree?deep=2")
}
