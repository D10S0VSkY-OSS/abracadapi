"""A document that tries to put its own code in the SDK."""

import httpx
from evil import Evil, models


def test_the_text_of_the_document_stays_as_text() -> None:
    seen: list[httpx.Request] = []

    def api(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(200, json={"+1": 3, "-1": 4, "__init__": "a", "日本": "b"})

    http = httpx.Client(transport=httpx.MockTransport(api))
    client = Evil(http_client=http, base_url="https://x.test")
    [name] = [name for name in dir(type(client.evil)) if not name.startswith("_")]
    answer = getattr(client.evil, name)("1", "2", "3", id="4", call="5")
    assert seen[0].url.path == '/a/1/2/3/"{evil()}\\'
    assert dict(seen[0].url.params) == {"call": "5"}
    assert (answer.plus_1, answer.minus_1) == (3, 4)
    assert answer.model_config["extra"] == "allow"
    assert callable(models.ABImportOs)
