package occura

import "fmt"

// Status says why a call has no value, by the numbers of docs/host.md. It is an
// error, so that errors.Is(err, occura.Exhausted) works.
type Status uint32

// The statuses of the host API, and of the module for a closed handle.
const (
	statusOK Status = iota
	KnownEmpty
	Exhausted
	Invalid
	Unsupported
	MissingZone
	OutOfRange
	InputLimit
	BudgetExceeded
	Unsynchronized
	MissingTime
	RepeatedTime
	NotAttempted

	ClosedHandle         Status = 1000
	statusBufferTooSmall Status = 1002
)

var statusNames = [...]string{
	"ok", "known-empty", "exhausted", "invalid", "unsupported", "missing-zone",
	"out-of-range", "input-limit", "budget-exceeded", "unsynchronized",
	"missing-time", "repeated-time", "not-attempted",
}

// String is the stable name of the status.
func (s Status) String() string {
	switch {
	case int(s) < len(statusNames):
		return statusNames[s]
	case s == ClosedHandle:
		return "closed-handle"
	}
	return fmt.Sprintf("status-%d", uint32(s))
}

func (s Status) Error() string { return "occura: " + s.String() }

// reasonBatchShape is that of arguments of a batch call that do not fit.
const reasonBatchShape = 5

// Error is a call without a value.
type Error struct {
	Status Status
	// Reason is the reason code of docs/host.md, or 0.
	Reason uint32
	// Line is that of the fault of a calendar file, or 0.
	Line    int
	message string
}

func (e *Error) Error() string {
	text := e.message
	if text == "" {
		text = e.Status.String()
	}
	if e.Line != 0 {
		return fmt.Sprintf("occura: line %d: %s", e.Line, text)
	}
	return "occura: " + text
}

// Unwrap gives the status.
func (e *Error) Unwrap() error { return e.Status }

// Message is the text of the status and reason of a row, or "" for codes that
// this build does not know.
func (e *Engine) Message(status Status, reason uint32) (text string, err error) {
	err = e.with(func(c *call) error {
		text, _ = c.string("occura_status_message", uint64(status), uint64(reason))
		return nil
	})
	return text, err
}
