#![no_main]
#[path = "../batch.rs"]
mod batch;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    batch::run(data);
});
