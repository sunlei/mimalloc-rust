//! Upstream's `test/test-free-batch.c` inspects cross-thread free batches in its own
//! copy of the allocator, so this target does not link `mimalloc-rust-sys`.

use std::ffi::c_int;
use std::process::ExitCode;

#[link(name = "upstream_test_free_batch", kind = "static")]
unsafe extern "C" {
    fn mi_test_free_batch_main() -> c_int;
}

fn main() -> ExitCode {
    // SAFETY: the C test takes no arguments and only calls its own allocator and libc.
    let failed = unsafe { mi_test_free_batch_main() };
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
