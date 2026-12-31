// Package occura evaluates RRULE, cron and Temporal schedules and iCalendar
// files. The recurrence logic is that of the Rust crate occura, run as a
// WebAssembly module with wazero, so the package needs no cgo.
//
// An instant is a [time.Time] of whole seconds. Results are in UTC.
package occura

import (
	"context"
	_ "embed"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"sync"
	"time"

	"github.com/tetratelabs/wazero"
	"github.com/tetratelabs/wazero/api"
)

//go:embed occura.wasm
var moduleBytes []byte

// compiled is shared, so that only the first engine compiles the module.
var compiled = wazero.NewCompilationCache()

// Engine is one instance of the module. It is safe for concurrent use, and
// runs one call at a time. Use several engines to evaluate in parallel.
type Engine struct {
	mu      sync.Mutex
	runtime wazero.Runtime
	module  api.Module
	// broken is why the instance can no longer be used.
	broken error
}

// New starts an engine. Close it after use.
func New(ctx context.Context) (*Engine, error) {
	config := wazero.NewRuntimeConfig().WithCompilationCache(compiled)
	runtime := wazero.NewRuntimeWithConfig(ctx, config)
	module, err := runtime.Instantiate(ctx, moduleBytes)
	if err != nil {
		_ = runtime.Close(ctx)
		return nil, fmt.Errorf("occura: %w", err)
	}
	return &Engine{runtime: runtime, module: module}, nil
}

// Close frees the engine with its schedules and batches.
func (e *Engine) Close(ctx context.Context) error {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.broken = errors.New("occura: the engine is closed")
	return e.runtime.Close(ctx)
}

var shared = sync.OnceValues(func() (*Engine, error) { return New(context.Background()) })

// Default is the engine of the package functions.
func Default() (*Engine, error) { return shared() }

// call is one locked use of the engine. Its buffers live until end.
type call struct {
	e       *Engine
	buffers []uint64
	out     uint32
}

// recordSize is that of the record of docs/wasm.md.
const recordSize = 24

// with runs f while it holds the engine. A trap or a bug in the sizes of the
// buffers panics inside, and becomes the error.
func (e *Engine) with(f func(c *call) error) (err error) {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.broken != nil {
		return e.broken
	}
	c := &call{e: e}
	defer func() {
		if r := recover(); r != nil {
			failed, ok := r.(failure)
			if !ok {
				panic(r)
			}
			if failed.trap {
				e.broken = failed.err
			}
			err = failed.err
		}
		if e.broken == nil {
			for _, address := range c.buffers {
				c.invoke("occura_free", address)
			}
		}
	}()
	c.out = c.alloc(recordSize)
	return f(c)
}

type failure struct {
	err  error
	trap bool
}

func (c *call) invoke(name string, args ...uint64) uint64 {
	// A call that has started ends by itself, within its effort.
	result, err := c.e.module.ExportedFunction(name).Call(context.Background(), args...)
	if err != nil {
		panic(failure{fmt.Errorf("occura: the module trapped: %w", err), true})
	}
	if len(result) == 0 {
		return 0
	}
	return result[0]
}

func (c *call) alloc(size int) uint32 {
	var address uint32
	if size >= 0 && size < 1<<31 {
		address = uint32(c.invoke("occura_alloc", uint64(size)))
	}
	if address == 0 {
		panic(failure{err: fmt.Errorf("occura: no memory for %d bytes", size)})
	}
	c.buffers = append(c.buffers, uint64(address))
	return address
}

func (c *call) write(address uint32, data []byte) {
	if !c.e.module.Memory().Write(address, data) {
		panic(failure{err: errors.New("occura: write outside the memory")})
	}
}

// read copies, since a later call can move the memory.
func (c *call) read(address uint32, size int) []byte {
	view, ok := c.e.module.Memory().Read(address, uint32(size))
	if !ok {
		panic(failure{err: errors.New("occura: read outside the memory")})
	}
	return append([]byte(nil), view...)
}

// text writes a string and gives its address and length.
func (c *call) text(s string) (uint64, uint64) {
	address := c.alloc(len(s))
	c.write(address, []byte(s))
	return uint64(address), uint64(len(s))
}

// optional is text that is absent if it is empty.
func (c *call) optional(s string) (uint64, uint64) {
	if s == "" {
		return 0, 0
	}
	return c.text(s)
}

type record struct {
	value  int64
	reason uint32
	count  uint32
	more   bool
}

func (c *call) record() record {
	b := c.read(c.out, recordSize)
	le := binary.LittleEndian
	return record{
		value:  int64(le.Uint64(b)),
		reason: le.Uint32(b[8:]),
		count:  le.Uint32(b[12:]),
		more:   le.Uint32(b[16:]) != 0,
	}
}

// run calls an export whose last argument is the record.
func (c *call) run(name string, args ...uint64) (record, error) {
	status := Status(c.invoke(name, append(args, uint64(c.out))...))
	r := c.record()
	if status == statusOK {
		return r, nil
	}
	reason := r.reason
	message, _ := c.string("occura_message")
	return r, &Error{Status: status, Reason: reason, message: message}
}

// string reads text of any length from an export that takes a buffer and its
// room after args, and asks again if the room was too small.
func (c *call) string(name string, args ...uint64) (string, record) {
	room := 256
	for {
		buffer := c.alloc(room)
		all := append(append([]uint64(nil), args...), uint64(buffer), uint64(room), uint64(c.out))
		status := Status(c.invoke(name, all...))
		r := c.record()
		switch {
		case status == statusBufferTooSmall && int(r.count) > room:
			room = int(r.count)
		case status == statusOK:
			return string(c.read(buffer, int(r.count))), r
		default:
			return "", r
		}
	}
}

// Versions is what the answers of this build depend on. Store it beside
// instants that you keep.
type Versions struct {
	Engine       string            `json:"engine"`
	TZDB         string            `json:"tzdb"`
	Profiles     map[string]string `json:"profiles"`
	ICalendar    string            `json:"icalendar"`
	TemporalSpec string            `json:"temporal_spec"`
}

// Versions of the engine, the zone data and each profile.
func (e *Engine) Versions() (v Versions, err error) {
	err = e.with(func(c *call) error {
		text, _ := c.string("occura_versions")
		return json.Unmarshal([]byte(text), &v)
	})
	return v, err
}

// seconds is an instant as the engine takes it.
func seconds(t time.Time) (int64, error) {
	if t.Nanosecond() != 0 {
		return 0, fmt.Errorf("occura: %v has a fraction of a second", t)
	}
	return t.Unix(), nil
}

func instant(seconds int64) time.Time { return time.Unix(seconds, 0).UTC() }
