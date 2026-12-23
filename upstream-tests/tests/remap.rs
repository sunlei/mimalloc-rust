//! Upstream's `test/test-remap.c` grows allocations with `mi_realloc`.

mod common;

use std::ffi::{c_char, c_int};
use std::process::ExitCode;

use mimalloc_rust_sys as _;

unsafe extern "C" {
    fn mi_test_remap_main(argc: c_int, argv: *const *const c_char) -> c_int;
}

fn main() -> ExitCode {
    // Match CMake's size limits in MiB for both linear and geometric growth.
    common::run(
        mi_test_remap_main,
        &[c"test-remap", c"mi", c"both", c"1", c"4", c"32"],
    )
}
