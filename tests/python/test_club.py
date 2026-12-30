"""An API where a person logs in with a browser, and with groups inside groups."""

import asyncio
import threading
from urllib.parse import parse_qs, parse_qsl, urlsplit

import httpx
import pytest
from club import ApiError, AsyncClub, Club, _login, browser_login


class Server:
    """The API and its server of tokens, in memory."""

    def __init__(self, *tokens: httpx.Response) -> None:
        self.tokens = list(tokens)
        self.forms: list[dict[str, str]] = []
        self.calls: list[httpx.Request] = []
        self.http = httpx.Client(transport=httpx.MockTransport(self.answer))

    def answer(self, request: httpx.Request) -> httpx.Response:
        self.calls.append(request)
        if request.url.path == "/token":
            self.forms.append(dict(parse_qsl(request.content.decode())))
            return self.tokens.pop(0)
        return httpx.Response(200, json=[])


def token(name: str, life: object = 3600, **more: str) -> httpx.Response:
    return httpx.Response(200, json={"access_token": name, "expires_in": life, **more})


class Person:
    """Opens the page and answers it, as a browser would."""

    def __init__(self, **answer: str) -> None:
        self.given = answer or {"code": "yes"}
        self.page = ""
        self.query: dict[str, str] = {}
        self.texts: list[str] = []

    def __call__(self, page: str) -> None:
        self.page = page
        self.query = {name: all[0] for name, all in parse_qs(urlsplit(page).query).items()}
        threading.Thread(target=self.visit).start()

    def visit(self) -> None:
        url = self.query["redirect_uri"]
        # A page that guesses the port does not know the state.
        stolen = httpx.get(url, params={"code": "evil", "state": "ñ"})
        good = httpx.get(url, params=self.given | {"state": self.query["state"]})
        self.texts = [f"{one.status_code} {one.text}" for one in (stolen, good)]


def test_a_person_logs_in_and_the_token_is_renewed() -> None:
    server, person = Server(token("one", 1, refresh_token="again"), token("two")), Person()
    session = browser_login(
        "me", scopes="read", params={"audience": "x"}, open_page=person, http_client=server.http
    )
    assert person.page.startswith("https://club.test/authorize?theme=dark&")
    assert (person.query["scope"], person.query["audience"]) == ("read", "x")
    assert server.forms[0]["code"] == "yes" and len(server.forms[0]["code_verifier"]) >= 43
    assert "client_secret" not in server.forms[0]

    # The first token ends at once.
    session._end = 0
    client = Club(token=session, http_client=server.http)
    client.chat.completions.list()
    client.chat.completions.list()
    assert [call.headers["authorization"] for call in server.calls[2:]] == ["Bearer two"] * 2
    assert server.forms[1] == {
        "grant_type": "refresh_token",
        "refresh_token": "again",
        "client_id": "me",
    }
    assert session.refresh_token == "again"
    assert person.texts[0].startswith("404") and "You can close" in person.texts[1]


def test_an_earlier_session_needs_no_browser() -> None:
    server = Server(httpx.Response(401), token("two", "3600", refresh_token="next"))
    session = browser_login(
        "me",
        client_secret="mine",
        refresh_token="old",
        open_page=lambda _: pytest.fail("the browser"),
        http_client=server.http,
    )
    assert (session(), session.refresh_token) == ("two", "next")
    # First in the header, and then in the body.
    assert ["client_secret" in form for form in server.forms] == [False, True]


def test_an_old_session_that_does_not_serve_asks_again() -> None:
    server = Server(httpx.Response(400, json={"error": "invalid_grant"}), token("new"))
    session = browser_login(
        "me", refresh_token="old", open_page=Person(), http_client=server.http
    )
    assert (session(), session.refresh_token) == ("new", None)
    session._end = 0
    with pytest.raises(ApiError, match="log in again"):
        session()


def test_the_person_may_say_no() -> None:
    with pytest.raises(ApiError, match="refused: not today"):
        browser_login("me", open_page=Person(error="no", error_description="not today"))


def test_a_login_is_not_done_in_the_clear(monkeypatch: pytest.MonkeyPatch) -> None:
    with pytest.raises(ValueError, match="only done over https"):
        browser_login("me", base_url="http://club.test")
    monkeypatch.delenv("CLUB_CLIENT_ID", raising=False)
    with pytest.raises(ValueError, match="CLUB_CLIENT_ID"):
        browser_login()
    with pytest.raises(ApiError, match="open_page"):
        browser_login("me", open_page=lambda _: False)


def test_the_places_may_be_in_another_document(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(_login, "DISCOVERY_URL", "https://id.test/known")
    found = {"authorization_endpoint": "https://id.test/yes", "token_endpoint": "/token"}

    def answer(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json=found) if request.method == "GET" else token("one")

    person = Person()
    http = httpx.Client(transport=httpx.MockTransport(answer))
    assert browser_login("me", open_page=person, http_client=http)() == "one"
    assert person.page.startswith("https://id.test/yes?") and person.query["scope"] == "openid"


def test_a_group_may_have_others() -> None:
    server = Server()
    client = Club(token="t", http_client=server.http)
    with pytest.raises(ApiError):
        client.chat.completions.create(text="hi")
    client.admin.staff.people.roles_.list("1")
    paths = [f"{call.method} {call.url.path}" for call in server.calls]
    assert paths == ["POST /api/chat/completions", "GET /api/people/1/roles"]
    transport = httpx.MockTransport(server.answer)
    other = AsyncClub(token="t", http_client=httpx.AsyncClient(transport=transport))
    assert asyncio.run(other.admin.staff.people.roles_.list("2")) == []
    assert not hasattr(client, "chat_completions")
