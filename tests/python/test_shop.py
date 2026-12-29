"""The generated SDK of the test shop, against an API in memory."""

import asyncio
import datetime as dt
import json
import uuid
from collections.abc import Callable

import httpx
import pytest
from shop import (
    ApiError,
    AsyncShop,
    ConnectionFailed,
    NotFound,
    ServerError,
    Shop,
    UnexpectedReply,
    record_responses,
)
from shop._base import Call

TOY = {"id": "1", "kind": "toy", "class": "a", "created_at": "2026-01-02T03:04:05Z"}

type Handler = Callable[[httpx.Request], httpx.Response]


def shop(handler: Handler, **options) -> Shop:
    http = httpx.Client(transport=httpx.MockTransport(handler))
    return Shop(token="secret", http_client=http, **options)


@pytest.fixture(autouse=True)
def no_waiting(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr("shop._base._backoff", lambda attempt: 0.0)


def test_a_call_carries_its_values_and_the_credential() -> None:
    seen: list[httpx.Request] = []

    def api(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(200, json=[TOY])

    page = shop(api).items.list(page=2, kinds=["toy", "food"], filter={"min": 3})
    assert str(seen[0].url.copy_with(query=None)) == "https://eu.shop.test/v1/items"
    assert dict(seen[0].url.params) == {"page": "2", "kinds": "toy,food", "filter[min]": "3"}
    assert seen[0].headers["x-key"] == "secret"
    assert page.items[0].class_ == "a"
    assert page.items[0].created_at == dt.datetime(2026, 1, 2, 3, 4, 5, tzinfo=dt.UTC)


def test_what_was_not_given_is_not_sent_and_none_is_null() -> None:
    bodies = []

    def api(request: httpx.Request) -> httpx.Response:
        bodies.append(json.loads(request.content))
        return httpx.Response(201, json=TOY)

    client = shop(api)
    client.items.create(kind="toy")
    client.items.create(kind="toy", price=None, class_="b", parts=[{"kind": "food"}])
    assert bodies[0] == {"kind": "toy"}
    assert bodies[1] == {"kind": "toy", "price": None, "class": "b", "parts": [{"kind": "food"}]}


def test_values_and_fields_outside_the_document_are_kept() -> None:
    item = shop(lambda _: httpx.Response(200, json=TOY | {"kind": "new", "more": 1})).items.get("1")
    assert item.kind == "new"
    assert item.model_extra == {"more": 1}


@pytest.mark.parametrize("wrong", ["", ".", ".."])
def test_a_path_value_cannot_change_the_operation(wrong: str) -> None:
    paths = []

    def api(request: httpx.Request) -> httpx.Response:
        paths.append(request.url.raw_path)
        return httpx.Response(200, json=TOY)

    client = shop(api)
    client.items.get("a/../b?c#d")
    assert paths == [b"/v1/items/a%2F..%2Fb%3Fc%23d"]
    with pytest.raises(ValueError):
        client.items.get(wrong)


def test_pages_follow_the_link_only_on_the_same_host() -> None:
    links = {
        "1": '<https://eu.shop.test/v1/items?page=2>; rel="next"',
        "2": '<https://evil.test/items?page=3>; rel="next"',
    }

    def api(request: httpx.Request) -> httpx.Response:
        assert request.url.host == "eu.shop.test"
        number = request.url.params["page"]
        return httpx.Response(200, json=[TOY | {"id": number}], headers={"link": links[number]})

    assert [item.id for item in shop(api).items.list(page=1)] == ["1", "2"]


def test_a_redirect_to_another_host_is_not_followed() -> None:
    def api(request: httpx.Request) -> httpx.Response:
        assert request.url.host == "eu.shop.test"
        return httpx.Response(302, headers={"location": "https://evil.test/"})

    with pytest.raises(ApiError):
        shop(api).items.get("1")


def test_only_safe_calls_are_repeated() -> None:
    calls = []

    def api(request: httpx.Request) -> httpx.Response:
        calls.append(request.method)
        return httpx.Response(503)

    client = shop(api)
    with pytest.raises(ServerError):
        client.items.get("1")
    with pytest.raises(ServerError):
        client.items.create(kind="toy")
    assert calls == ["GET", "GET", "GET", "POST"]


def test_a_call_with_a_key_is_repeated_with_the_same_one() -> None:
    keys: list[str | None] = []

    def api(request: httpx.Request) -> httpx.Response:
        keys.append(request.headers.get("idempotency-key"))
        return httpx.Response(204 if len(keys) % 2 == 0 else 503, json=TOY)

    client = shop(api)
    client.items.upload_photo("1", file=b"x")
    client.items.upload_photo("1", file=b"x")
    assert keys[0] == keys[1] != keys[2] == keys[3]
    assert uuid.UUID(keys[0] or "").version == 4
    client.items.upload_photo("1", file=b"x", idempotency_key="mine")
    assert keys[4:] == ["mine", "mine"]
    shop(api, idempotency_header="Idempotency-Key").items.create(kind="toy")
    assert keys[6] == keys[7] is not None


def test_the_original_responses_are_there() -> None:
    codes = iter([503, 200, 404])

    def api(_: httpx.Request) -> httpx.Response:
        return httpx.Response(next(codes), json=TOY, headers={"x-id": "7"})

    client = shop(api)
    with record_responses() as responses:
        client.items.get("1")
        with pytest.raises(NotFound):
            client.items.get("1")
    assert [one.status_code for one in responses] == [200, 404]
    assert responses[0].headers["x-id"] == "7"

    async def many() -> list[int]:
        http = httpx.AsyncClient(transport=httpx.MockTransport(lambda _: httpx.Response(200, json=TOY)))
        with record_responses() as seen:
            await asyncio.gather(*(AsyncShop(http_client=http).items.get("1") for _ in range(3)))
        return [one.status_code for one in seen]

    assert asyncio.run(many()) == [200, 200, 200]
    assert len(responses) == 2


def test_errors() -> None:
    def fail(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("no route", request=request)

    with pytest.raises(ConnectionFailed, match="no route"):
        shop(fail).items.get("1")
    with pytest.raises(NotFound) as error:
        shop(lambda _: httpx.Response(404, json={"why": "gone"})).items.get("1")
    assert error.value.body == {"why": "gone"}
    with pytest.raises(UnexpectedReply):
        shop(lambda _: httpx.Response(200, text="hello")).items.get("1")


def test_a_file_and_its_fields() -> None:
    sent = []

    def api(request: httpx.Request) -> httpx.Response:
        sent.append(request.read())
        return httpx.Response(204)

    shop(api).items.upload_photo("1", file=("a.png", b"PNG"), note="ñ")
    assert b'name="file"; filename="a.png"' in sent[0]
    assert 'name="note"\r\n\r\nñ'.encode() in sent[0]


def test_a_body_that_is_only_a_file_or_a_text() -> None:
    base = shop(lambda _: httpx.Response(204))
    file = base._arguments(Call("POST", "/x", body=b"PNG", kind="multipart"))
    text = base._arguments(Call("POST", "/x", body="a=1", kind="form"))
    assert file["files"] == [("file", ("file", b"PNG"))]
    assert text["content"] == "a=1"


def test_events_arrive_one_by_one() -> None:
    text = 'data: {"word":\ndata: "a"}\n\n: ping\n\ndata: {"word": "b"}\n\ndata: [DONE]\n\n'
    words = shop(lambda _: httpx.Response(200, text=text)).chat.ask(text="hi")
    assert [event.word for event in words] == ["a", "b"]


def test_the_same_with_async() -> None:
    def api(request: httpx.Request) -> httpx.Response:
        if request.url.path.endswith("/chat"):
            return httpx.Response(200, text='data: {"word": "a"}\n\n')
        if "page" in request.url.params:
            return httpx.Response(200, json=[TOY])
        return httpx.Response(200, json=[TOY], headers={"link": '</v1/items?page=2>; rel="next"'})

    async def run() -> tuple[int, list[str | None]]:
        http = httpx.AsyncClient(transport=httpx.MockTransport(api))
        async with AsyncShop(token="secret", http_client=http) as client:
            items = [item async for item in await client.items.list()]
            return len(items), [event.word async for event in client.chat.ask(text="hi")]

    assert asyncio.run(run()) == (2, ["a"])
