"""An API of AWS, which takes a signature in each request."""

import asyncio
import json
from datetime import UTC, datetime
from pathlib import Path

import httpx
import pytest
from files import AsyncFiles, Files
from files._aws import sign

CASES = json.loads((Path(__file__).parents[2] / "crates/cli/tests/data/aws.json").read_text())


@pytest.mark.parametrize("case", CASES, ids=lambda case: case["url"])
def test_signs_as_the_library_of_aws(case: dict) -> None:
    """The signatures of the file are made by botocore."""
    request = httpx.Request(
        case["method"], case["url"], headers=case["headers"], content=case["body"].encode()
    )
    sign(request, case["service"], case["secret"], datetime(2026, 1, 2, 3, 4, 5, tzinfo=UTC))
    assert request.headers["authorization"] == case["authorization"]


def test_each_request_is_signed(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("AWS_ACCESS_KEY_ID", "env")
    monkeypatch.setenv("AWS_SECRET_ACCESS_KEY", "key")
    monkeypatch.delenv("AWS_SESSION_TOKEN", raising=False)
    calls: list[httpx.Request] = []

    def answer(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(200, json={"name": "a"})

    transport = httpx.MockTransport(answer)
    Files(http_client=httpx.Client(transport=transport)).files.read("box", "a b")
    client = AsyncFiles(
        token=lambda: "me:key:session", http_client=httpx.AsyncClient(transport=transport)
    )
    asyncio.run(client.files.write("box", "a", name="ñ"))
    assert str(calls[0].url) == "https://s3.eu-west-1.amazonaws.com/box/a%20b"
    for call, who in zip(calls, ("env", "me"), strict=True):
        start = f"AWS4-HMAC-SHA256 Credential={who}/{call.headers['x-amz-date'][:8]}"
        assert call.headers["authorization"].startswith(f"{start}/eu-west-1/s3/aws4_request")
    assert calls[1].headers["x-amz-security-token"] == "session"
    assert json.loads(calls[1].content) == {"name": "ñ"}


def test_a_credential_without_its_secret_is_an_error() -> None:
    with pytest.raises(ValueError, match="KEY_ID:SECRET"):
        Files(token="alone").files.read("box", "a")
