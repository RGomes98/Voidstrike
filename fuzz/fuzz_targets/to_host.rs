#![no_main]

use libfuzzer_sys::fuzz_target;
use voidstrike_fuzz::{host, seeds};

fuzz_target!(init: seeds::write("to_host", seeds::to_host()), |data: &[u8]| host(data));
