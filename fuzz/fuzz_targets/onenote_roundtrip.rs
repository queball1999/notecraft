#![no_main]

#[path = "../checks/onenote.rs"]
mod checks;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    checks::check_roundtrip(data);
});
