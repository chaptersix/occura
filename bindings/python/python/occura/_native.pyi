from collections.abc import Iterable
from datetime import datetime
from types import GenericAlias
from typing import Any, Generic, SupportsIndex, TypeVar, final, overload

from typing_extensions import Buffer, disjoint_base

_Instant = TypeVar("_Instant", int, datetime)
_AnyInstant = SupportsIndex | datetime
_Strings = str | Iterable[str]
_Optional = str | Iterable[str | None] | None
_Cursors = _AnyInstant | Buffer | Iterable[_AnyInstant]

__all__ = [
    "STATUS_NAMES",
    "Answers",
    "Batch",
    "Best",
    "BudgetExceeded",
    "Calendar",
    "Cancel",
    "Due",
    "Entries",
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
    "Reduced",
    "RepeatedTime",
    "Rows",
    "Schedule",
    "Spans",
    "TemporalCalendar",
    "Unsupported",
    "Unsynchronized",
    "Versions",
    "open",
    "open_calendar",
    "open_temporal_spec",
    "status_message",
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
    @property
    def icalendar(self) -> str: ...
    @property
    def temporal_spec(self) -> str: ...

def versions() -> Versions: ...
def status_message(status: SupportsIndex, reason: SupportsIndex) -> str | None: ...

_Ranges = Iterable[tuple[int, int, int]]

@final
class TemporalCalendar:
    def __new__(
        cls,
        *,
        second: _Ranges = ...,
        minute: _Ranges = ...,
        hour: _Ranges = ...,
        day_of_month: _Ranges = ...,
        month: _Ranges = ...,
        year: _Ranges = ...,
        day_of_week: _Ranges = ...,
        comment: str = ...,
    ) -> TemporalCalendar: ...

def open_temporal_spec(
    *,
    calendars: Iterable[TemporalCalendar] = ...,
    intervals: Iterable[tuple[int, int]] = ...,
    cron_strings: Iterable[str] = ...,
    exclusions: Iterable[TemporalCalendar] = ...,
    start: _AnyInstant | None = None,
    end: _AnyInstant | None = None,
    zone: str | None = None,
    policy: str | None = None,
    length: str | None = None,
) -> Schedule: ...

@final
class Cancel:
    def __new__(cls) -> Cancel: ...
    def cancel(self) -> None: ...
    @property
    def cancelled(self) -> bool: ...
def open(
    format: str,
    text: str,
    start: str | None = None,
    zone: str | None = None,
    policy: str | None = None,
    length: str | None = None,
) -> Schedule: ...
def open_calendar(
    text: str | Buffer,
    zone: str | None = None,
    policy: str | None = None,
    zones: str = "bundled",
) -> Calendar: ...

@final
class Page(Generic[_Instant]):
    def __class_getitem__(cls, item: Any) -> GenericAlias: ...
    @property
    def items(self) -> tuple[_Instant, ...]: ...
    @property
    def more(self) -> _Instant | None: ...

@final
class Spans(Generic[_Instant]):
    def __class_getitem__(cls, item: Any) -> GenericAlias: ...
    @property
    def items(self) -> tuple[tuple[_Instant, _Instant, _Instant], ...]: ...
    @property
    def more(self) -> tuple[_Instant, _Instant] | None: ...

@final
class Schedule:
    @overload
    def next(self, after: SupportsIndex, *, effort: int = 100_000) -> int: ...
    @overload
    def next(self, after: datetime, *, effort: int = 100_000) -> datetime: ...
    @overload
    def previous(self, before: SupportsIndex, *, effort: int = 100_000) -> int: ...
    @overload
    def previous(self, before: datetime, *, effort: int = 100_000) -> datetime: ...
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
    @overload
    def end_of(self, start: SupportsIndex, *, effort: int = 100_000) -> int | None: ...
    @overload
    def end_of(self, start: datetime, *, effort: int = 100_000) -> datetime | None: ...
    def unmatched(self, *, effort: int = 100_000) -> tuple[int, ...]: ...
    @overload
    def overlapping(
        self, start: SupportsIndex, end: SupportsIndex, max_items: int, *, effort: int = 100_000
    ) -> Spans[int]: ...
    @overload
    def overlapping(
        self, start: datetime, end: datetime, max_items: int, *, effort: int = 100_000
    ) -> Spans[datetime]: ...
    @overload
    def resume_overlapping(
        self,
        start: SupportsIndex,
        end: SupportsIndex,
        last_start: SupportsIndex,
        last_key: SupportsIndex,
        max_items: int,
        *,
        effort: int = 100_000,
    ) -> Spans[int]: ...
    @overload
    def resume_overlapping(
        self,
        start: datetime,
        end: datetime,
        last_start: datetime,
        last_key: datetime,
        max_items: int,
        *,
        effort: int = 100_000,
    ) -> Spans[datetime]: ...

@final
class Rows:
    def __new__(
        cls,
        format: _Strings,
        text: Iterable[str],
        start: _Optional = None,
        zone: _Optional = None,
        policy: _Optional = None,
        length: _Optional = None,
    ) -> Rows: ...
    def __len__(self) -> int: ...
    def open(self) -> Batch: ...
    def next(
        self,
        after: _Cursors,
        *,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Answers: ...
    def earliest(
        self,
        after: _Cursors,
        most: int,
        *,
        best: Best | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Reduced: ...
    def least(
        self,
        after: _Cursors,
        group: Buffer | Iterable[SupportsIndex],
        groups: int,
        *,
        best: Best | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Reduced: ...
    def due(
        self,
        start: _AnyInstant,
        end: _AnyInstant,
        max_items: int,
        *,
        max_pairs: int | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Due: ...
    def spans(
        self,
        start: _AnyInstant,
        end: _AnyInstant,
        max_items: int,
        *,
        max_entries: int | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Entries: ...

@disjoint_base
class Batch:
    def __len__(self) -> int: ...
    def row(self, row: SupportsIndex) -> Schedule: ...
    def next(
        self,
        after: _Cursors,
        *,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Answers: ...
    def earliest(
        self,
        after: _Cursors,
        most: int,
        *,
        best: Best | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Reduced: ...
    def least(
        self,
        after: _Cursors,
        group: Buffer | Iterable[SupportsIndex],
        groups: int,
        *,
        best: Best | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Reduced: ...
    def due(
        self,
        start: _AnyInstant,
        end: _AnyInstant,
        max_items: int,
        *,
        max_pairs: int | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Due: ...
    def spans(
        self,
        start: _AnyInstant,
        end: _AnyInstant,
        max_items: int,
        *,
        max_entries: int | None = None,
        effort: int = 100_000,
        call_effort: int | None = None,
        rows: range | None = None,
        threads: int = 1,
        cancel: Cancel | None = None,
    ) -> Entries: ...

@final
class Calendar(Batch):
    @property
    def kind(self) -> tuple[str, ...]: ...
    @property
    def uid(self) -> tuple[str | None, ...]: ...
    @property
    def method(self) -> tuple[str | None, ...]: ...
    @property
    def line(self) -> memoryview: ...
    @property
    def fault_line(self) -> memoryview: ...
    def zone_versions(self, row: SupportsIndex) -> tuple[tuple[str, str], ...] | None: ...

@final
class Answers:
    def __len__(self) -> int: ...
    @property
    def status(self) -> memoryview: ...
    @property
    def reason(self) -> memoryview: ...
    @property
    def unix(self) -> memoryview: ...
    @property
    def resume(self) -> int | None: ...

@final
class Reduced:
    def __len__(self) -> int: ...
    @property
    def status(self) -> memoryview: ...
    @property
    def reason(self) -> memoryview: ...
    @property
    def unix(self) -> memoryview: ...
    @property
    def resume(self) -> int | None: ...
    @property
    def best(self) -> Best: ...

@final
class Best:
    def __len__(self) -> int: ...
    @property
    def row(self) -> memoryview: ...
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
    @property
    def resume(self) -> int | None: ...

@final
class Entries:
    @property
    def status(self) -> memoryview: ...
    @property
    def reason(self) -> memoryview: ...
    @property
    def more(self) -> memoryview: ...
    @property
    def row(self) -> memoryview: ...
    @property
    def key(self) -> memoryview: ...
    @property
    def start(self) -> memoryview: ...
    @property
    def end(self) -> memoryview: ...
    @property
    def resume(self) -> int | None: ...

class OccuraError(Exception):
    status: int
    reason: int
    line: int | None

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
