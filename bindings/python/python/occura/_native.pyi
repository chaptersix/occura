from collections.abc import Iterable
from datetime import datetime
from typing import Generic, SupportsIndex, TypeVar, final

from typing_extensions import Buffer

_Instant = TypeVar("_Instant", int, datetime)
_Strings = str | Iterable[str]
_Optional = str | Iterable[str | None] | None
_Cursors = SupportsIndex | datetime | Buffer | Iterable[SupportsIndex | datetime]

__all__ = [
    "STATUS_NAMES",
    "Answers",
    "Batch",
    "BudgetExceeded",
    "Due",
    "Exhausted",
    "InputLimit",
    "Invalid",
    "KnownEmpty",
    "MissingTime",
    "MissingZone",
    "NoOccurrence",
    "OccuraError",
    "OutOfRange",
    "Page",
    "RepeatedTime",
    "Rows",
    "Schedule",
    "Unsupported",
    "Unsynchronized",
    "Versions",
    "open",
    "versions",
]

STATUS_NAMES: dict[int, str]

@final
class Versions:
    @property
    def engine(self) -> str: ...
    @property
    def tzdb(self) -> str: ...
    @property
    def profiles(self) -> dict[str, str]: ...

def versions() -> Versions: ...
def open(
    format: str,
    text: str,
    start: str | None = None,
    zone: str | None = None,
    policy: str | None = None,
) -> Schedule: ...

@final
class Page(Generic[_Instant]):
    @property
    def items(self) -> tuple[_Instant, ...]: ...
    @property
    def more(self) -> _Instant | None: ...

@final
class Schedule:
    def next(self, after: _Instant, *, effort: int = 100_000) -> _Instant: ...
    def matches(self, at: int | datetime, *, effort: int = 100_000) -> bool: ...
    def between(
        self, start: _Instant, end: _Instant, max_items: int, *, effort: int = 100_000
    ) -> Page[_Instant]: ...
    def resume(
        self,
        start: _Instant,
        end: _Instant,
        last: _Instant,
        max_items: int,
        *,
        effort: int = 100_000,
    ) -> Page[_Instant]: ...

@final
class Rows:
    def __new__(
        cls,
        format: _Strings,
        text: Iterable[str],
        start: _Optional = None,
        zone: _Optional = None,
        policy: _Optional = None,
    ) -> Rows: ...
    def __len__(self) -> int: ...
    def open(self) -> Batch: ...
    def next(
        self, after: _Cursors, *, effort: int = 100_000, threads: int = 1
    ) -> Answers: ...
    def due(
        self,
        start: _Instant,
        end: _Instant,
        max_items: int,
        *,
        effort: int = 100_000,
        threads: int = 1,
    ) -> Due: ...

@final
class Batch:
    def __len__(self) -> int: ...
    def next(
        self, after: _Cursors, *, effort: int = 100_000, threads: int = 1
    ) -> Answers: ...
    def due(
        self,
        start: _Instant,
        end: _Instant,
        max_items: int,
        *,
        effort: int = 100_000,
        threads: int = 1,
    ) -> Due: ...

@final
class Answers:
    def __len__(self) -> int: ...
    @property
    def status(self) -> memoryview: ...
    @property
    def reason(self) -> memoryview: ...
    @property
    def unix(self) -> memoryview: ...

@final
class Due:
    @property
    def status(self) -> memoryview: ...
    @property
    def reason(self) -> memoryview: ...
    @property
    def more(self) -> memoryview: ...
    @property
    def row(self) -> memoryview: ...
    @property
    def unix(self) -> memoryview: ...

class OccuraError(Exception):
    status: int
    reason: int

class NoOccurrence(OccuraError): ...
class KnownEmpty(NoOccurrence): ...
class Exhausted(NoOccurrence): ...
class Invalid(OccuraError): ...
class Unsupported(OccuraError): ...
class MissingZone(OccuraError): ...
class OutOfRange(OccuraError): ...
class InputLimit(OccuraError): ...
class BudgetExceeded(OccuraError): ...
class Unsynchronized(OccuraError): ...
class MissingTime(OccuraError): ...
class RepeatedTime(OccuraError): ...
