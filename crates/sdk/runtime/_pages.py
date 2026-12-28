"""Lists that come in pages."""

from __future__ import annotations

from collections.abc import AsyncIterator, Awaitable, Callable, Iterator
from dataclasses import dataclass, field


@dataclass
class Page[T]:
    """One page. Iterating goes on through the next ones."""

    items: list[T]
    _next: Callable[[], Page[T]] | None = field(default=None, repr=False)

    @property
    def has_next(self) -> bool:
        return self._next is not None

    def next_page(self) -> Page[T] | None:
        return self._next() if self._next else None

    def __iter__(self) -> Iterator[T]:
        page: Page[T] | None = self
        while page is not None:
            yield from page.items
            page = page.next_page()


@dataclass
class AsyncPage[T]:
    """One page. ``async for`` goes on through the next ones."""

    items: list[T]
    _next: Callable[[], Awaitable[AsyncPage[T]]] | None = field(default=None, repr=False)

    @property
    def has_next(self) -> bool:
        return self._next is not None

    async def next_page(self) -> AsyncPage[T] | None:
        return await self._next() if self._next else None

    async def __aiter__(self) -> AsyncIterator[T]:
        page: AsyncPage[T] | None = self
        while page is not None:
            for item in page.items:
                yield item
            page = await page.next_page()
