#![no_main]

use libfuzzer_sys::fuzz_target;
use voidstrike_fuzz::{guest, seeds};

fuzz_target!(init: seeds::write("to_crew", seeds::to_crew()), |data: &[u8]| guest(data));
