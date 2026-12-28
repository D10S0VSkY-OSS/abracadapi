"""What can go wrong in a call."""

from __future__ import annotations

from typing import Any

import httpx


class ApiError(Exception):
    """The base of every error of this package."""


class ConnectionFailed(ApiError):
    """The API could not be reached, or did not answer in time."""


class UnexpectedReply(ApiError):
    """The API answered something that its document does not describe."""

    def __init__(self, message: str, body: Any) -> None:
        super().__init__(message)
        self.body = body


class StatusError(ApiError):
    """The API answered with an error status."""

    def __init__(self, response: httpx.Response) -> None:
        self.status_code = response.status_code
        self.headers = response.headers
        try:
            self.body: Any = response.json()
        except ValueError:
            self.body = response.text
        super().__init__(f"HTTP {self.status_code}: {str(self.body)[:500]}")


class BadRequest(StatusError):
    """400 or 422: the values of the call are not valid."""


class NotAuthenticated(StatusError):
    """401: the credential is missing or not valid."""


class NotAllowed(StatusError):
    """403: the credential does not give access."""


class NotFound(StatusError):
    """404"""


class Conflict(StatusError):
    """409"""


class TooManyRequests(StatusError):
    """429, after the retries."""


class ServerError(StatusError):
    """500 or higher."""


_BY_STATUS: dict[int, type[StatusError]] = {
    400: BadRequest,
    401: NotAuthenticated,
    403: NotAllowed,
    404: NotFound,
    409: Conflict,
    422: BadRequest,
    429: TooManyRequests,
}


def error_of(response: httpx.Response) -> StatusError:
    fallback = ServerError if response.status_code >= 500 else StatusError
    return _BY_STATUS.get(response.status_code, fallback)(response)
