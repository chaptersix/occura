from collections.abc import Iterable
from datetime import datetime
from types import GenericAlias
from typing import Any, Generic, SupportsIndex, TypeVar, final, overload

from typing_extensions import Buffer

_Instant = TypeVar("_Instant", int, datetime)
_AnyInstant = SupportsIndex | datetime
_Strings = str | Iterable[str]
_Optional = str | Iterable[str | None] | None
_Cursors = _AnyInstant | Buffer | Iterable[_AnyInstant]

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
    def __class_getitem__(cls, item: Any) -> GenericAlias: ...
    @property
    def items(self) -> tuple[_Instant, ...]: ...
    @property
    def more(self) -> _Instant | None: ...

@final
class Schedule:
    @overload
    def next(self, after: SupportsIndex, *, effort: int = 100_000) -> int: ...
    @overload
    def next(self, after: datetime, *, effort: int = 100_000) -> datetime: ...
    def matches(self, at: _AnyInstant, *, effort: int = 100_000) -> bool: ...
    @overload
    def between(
        self, start: SupportsIndex, end: SupportsIndex, max_items: int, *, effort: int = 100_000
    ) -> Page[int]: ...
    @overload
    def between(
        self, start: datetime, end: datetime, max_items: int, *, effort: int = 100_000
    ) -> Page[datetime]: ...
    @overload
    def resume(
        self,
        start: SupportsIndex,
        end: SupportsIndex,
        last: SupportsIndex,
        max_items: int,
        *,
        effort: int = 100_000,
    ) -> Page[int]: ...
    @overload
    def resume(
        self,
        start: datetime,
        end: datetime,
        last: datetime,
        max_items: int,
        *,
        effort: int = 100_000,
    ) -> Page[datetime]: ...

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
        start: _AnyInstant,
        end: _AnyInstant,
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
        start: _AnyInstant,
        end: _AnyInstant,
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
