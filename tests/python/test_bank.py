"""Credentials: several at once, tokens that change and OAuth."""

import asyncio
from urllib.parse import parse_qs

import httpx
import pytest
from bank import AsyncBank, Bank, NotAuthenticated


class Api:
    """Gives tokens t1, t2… and refuses the ones that it was told to forget."""

    def __init__(self, *, only_body: bool = False, life: int = 3600) -> None:
        self.only_body, self.life = only_body, life
        self.asked: list[httpx.Request] = []
        self.calls: list[httpx.Request] = []
        self.forgotten: set[str] = set()
        self.given = 0

    def __call__(self, request: httpx.Request) -> httpx.Response:
        if request.url.path != "/oauth/token":
            self.calls.append(request)
            is_known = request.headers.get("authorization") not in self.forgotten
            body = [1.5] if request.url.path.endswith("/rates") else {"name": "Ada"}
            return httpx.Response(200 if is_known else 401, json=body)
        self.asked.append(request)
        if self.only_body and "authorization" in request.headers:
            return httpx.Response(401, json={"error": "invalid_client"})
        self.given += 1
        return httpx.Response(
            200, json={"access_token": f"t{self.given}", "expires_in": self.life}
        )

    def sync(self, **options) -> Bank:
        return Bank(http_client=httpx.Client(transport=httpx.MockTransport(self)), **options)

    def sent(self) -> list[str | None]:
        return [request.headers.get("authorization") for request in self.calls]


def test_a_client_id_is_changed_for_a_token_once() -> None:
    api = Api()
    client = api.sync(client_id="me", client_secret="s3cret", scopes="read")
    client.accounts.get_me()
    client.accounts.get_me()
    assert api.sent() == ["Bearer t1", "Bearer t1"]
    assert str(api.asked[0].url) == "https://bank.test/oauth/token"
    assert parse_qs(api.asked[0].content.decode()) == {
        "grant_type": ["client_credentials"],
        "scope": ["read"],
    }
    assert api.asked[0].headers["authorization"].startswith("Basic ")


def test_a_server_that_only_takes_the_secret_in_the_body() -> None:
    api = Api(only_body=True)
    api.sync(client_id="me", client_secret="s3cret").accounts.get_me()
    assert parse_qs(api.asked[1].content.decode())["client_secret"] == ["s3cret"]
    assert api.sent() == ["Bearer t1"]


def test_a_forgotten_token_is_asked_for_again_only_once() -> None:
    api = Api()
    client = api.sync(client_id="me", client_secret="s3cret")
    client.accounts.get_me()
    api.forgotten = {"Bearer t1"}
    client.accounts.get_me()
    assert api.sent() == ["Bearer t1", "Bearer t1", "Bearer t2"]
    api.forgotten = {"Bearer t2", "Bearer t3"}
    with pytest.raises(NotAuthenticated):
        client.accounts.get_me()
    assert len(api.asked) == 3


def test_an_expired_token_is_not_used() -> None:
    api = Api(life=0)
    client = api.sync(client_id="me", client_secret="s3cret")
    client.accounts.get_me()
    assert client._grant is not None
    client._grant._end = 0.0
    client.accounts.get_me()
    assert api.sent() == ["Bearer t1", "Bearer t2"]


def test_a_secret_is_only_sent_over_https() -> None:
    with pytest.raises(ValueError, match="https"):
        Bank(client_id="me", client_secret="s", token_url="http://bank.test/token")


def test_several_credentials_go_together() -> None:
    api = Api()
    api.sync(token="jwt", app_key="k", person="ada:pw").accounts.list_rates()
    assert api.sent() == ["Bearer jwt"]
    assert api.calls[0].url.params["key"] == "k"
    api.sync(person="ada:pw").accounts.get_me()
    assert api.sent()[1] == "Basic YWRhOnB3"


def test_the_word_bearer_is_not_repeated() -> None:
    api = Api()
    api.sync(token="Bearer jwt").accounts.get_me()
    assert api.sent() == ["Bearer jwt"]


def test_credentials_come_from_variables(monkeypatch: pytest.MonkeyPatch) -> None:
    api = Api()
    monkeypatch.setenv("BANK_APP_KEY", "k")
    monkeypatch.setenv("BANK_CLIENT_ID", "me")
    monkeypatch.setenv("BANK_CLIENT_SECRET", "s3cret")
    api.sync().accounts.get_me()
    assert api.sent() == ["Bearer t1"]
    assert api.calls[0].url.params["key"] == "k"
    monkeypatch.setenv("BANK_TOKEN", "own")
    api.sync().accounts.get_me()
    assert api.sent()[1] == "Bearer own"


def test_a_token_may_be_a_function() -> None:
    api = Api()
    tokens = iter(["a", "b"])
    client = api.sync(token=lambda: next(tokens))
    client.accounts.get_me()
    client.accounts.get_me()
    assert api.sent() == ["Bearer a", "Bearer b"]


def test_async_asks_for_one_token_among_many_calls() -> None:
    api = Api()

    async def fresh() -> str:
        return "own"

    async def main() -> None:
        http = httpx.AsyncClient(transport=httpx.MockTransport(api))
        client = AsyncBank(client_id="me", client_secret="s3cret", http_client=http)
        await asyncio.gather(*(client.accounts.get_me() for _ in range(5)))
        await AsyncBank(token=fresh, http_client=http).accounts.get_me()

    asyncio.run(main())
    assert len(api.asked) == 1
    assert api.sent() == ["Bearer t1"] * 5 + ["Bearer own"]
