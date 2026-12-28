"""Server-sent events."""

from __future__ import annotations

from collections.abc import AsyncIterator, Iterator


class Reader:
    """Joins the lines of a stream into the data of each event."""

    def __init__(self) -> None:
        self._data: list[str] = []

    def feed(self, line: str) -> str | None:
        """The data of an event when ``line`` ends one."""
        if line:
            name, _, value = line.partition(":")
            if name == "data":
                self._data.append(value.removeprefix(" "))
            return None
        data, self._data = "\n".join(self._data), []
        # Several APIs close the stream with this word instead of an event.
        return data if data and data != "[DONE]" else None


def events(lines: Iterator[str]) -> Iterator[str]:
    reader = Reader()
    for line in lines:
        if data := reader.feed(line):
            yield data


async def async_events(lines: AsyncIterator[str]) -> AsyncIterator[str]:
    reader = Reader()
    async for line in lines:
        if data := reader.feed(line):
            yield data
