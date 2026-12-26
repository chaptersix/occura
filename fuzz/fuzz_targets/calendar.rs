#![no_main]
#[path = "../calendar.rs"]
mod calendar;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    calendar::run(data);
});
