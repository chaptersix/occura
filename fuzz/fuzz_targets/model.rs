#![no_main]
#[path = "../../design/model.rs"]
mod model;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: [u8; 12]| model::check(input));
