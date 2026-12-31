package occura

import (
	"fmt"
	"os"
)

// OCCURA_WASM runs the tests on another build of the module than the one that
// is committed, as `mise run go` does with a build of the sources.
func init() {
	path := os.Getenv("OCCURA_WASM")
	if path == "" {
		return
	}
	data, err := os.ReadFile(path)
	if err != nil {
		panic(fmt.Sprintf("OCCURA_WASM: %v", err))
	}
	moduleBytes = data
}
