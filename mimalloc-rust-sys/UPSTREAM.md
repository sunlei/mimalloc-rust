# Upstream mimalloc

| | |
|---|---|
| Repository | https://github.com/microsoft/mimalloc |
| Tag | [`v3.7.3`](https://github.com/microsoft/mimalloc/releases/tag/v3.7.3) (upstream readme's recommended release, dated 2026-12-22) |
| Commit | `b6d7aea7fb5715860553ed358d8beccab6de7902` |
| Location | `c_src/mimalloc` (git submodule) |
| Local patches | None |

Only `include/` and `src/static.c` (which `#include`s every other source file) take part in the build.

## Build configuration

`build.rs` reproduces the defines and compiler flags that upstream's `CMakeLists.txt` produces for a release static library on the supported targets. Warning flags are not mirrored.

| Setting | When | Upstream reference |
|---|---|---|
| `MI_DEBUG=0`, `NDEBUG=1` | default | CMake release build; `decl.h` would otherwise default `MI_DEBUG` to 2 because cc never defines `NDEBUG` |
| `MI_DEBUG=2` | `debug` feature | CMake Debug build (`MI_DEBUG=INTERNAL`) |
| `MI_GUARDED=0`, or `MI_GUARDED=2` with the `debug` feature | always | CMake's `MI_GUARDED=DEFAULT`, which is `FULL` (`MI_GUARDED=2`, fine-grained sample rates) in a Debug build. Set explicitly so that `build.rs` also reports it to Rust as `cfg(mi_guarded)`. With `MI_DEBUG=2` alone, the headers would pick `MI_GUARDED=1`, whose padded aligned allocations failed an internal assertion in v3.6.0 when guarded sampling was on; upstream fixed the assertion, a false positive, in v3.6.1 ([microsoft/mimalloc#1457](https://github.com/microsoft/mimalloc/issues/1457)) |
| `MI_PROFILE` not set (`config.h` default 1) | always | CMake's default when `MI_DEBUG` is off. A CMake Debug build uses `MI_PROFILE=2`, which allows finer profiling sample rates (below 64 KiB) and selects `MI_SAMPLE=2` |
| `MI_SECURE=4` | `secure` feature | `MI_SECURE=ON`; `config.h` enables `MI_SECURE_ENV` by default, so only `show_stats`, `verbose`, `show_errors` and `allow_thp` are read from the environment in non-elevated processes |
| `MI_LIBC_MUSL=1` | musl targets | `MI_LIBC_MUSL=ON`, which upstream expects the builder to set; it changes thread-pointer selection in `prim-tls.h` |
| `MI_HAS_UNISTDH=1` | Unix targets | CMake when `unistd.h` exists, including builds without profiling |
| `MI_HAS_EXECINFOH=1` | macOS and Linux glibc | CMake when `MI_PROFILE` is on and `backtrace` from `execinfo.h` is linkable; the profiler records sample backtraces with it |
| `MI_DEFAULT_ALLOW_THP=0` | `no_thp` feature on Linux/Android | What `MI_NO_THP=ON` turns into. Defining the C macro `MI_NO_THP` instead would only skip `madvise` and keep the runtime option enabled |
| `-ftls-model=initial-exec` | default | CMake for Clang/GNU |
| `-ftls-model=local-dynamic` | musl targets, or `local_dynamic_tls` feature | CMake static musl build (issue #644), or `MI_TLS_MODEL=LOCAL_DYNAMIC` |
| `-fvisibility=hidden` | always | CMake for Clang/GNU. In a static build `mi_decl_export` is empty, so this hides the `mi_*` API from dynamic export too; static linking still resolves it |
| `-mno-outline` | Clang | CMake for Clang |
| `-march=armv8.3-a`, `-Xclang -fno-split-cold-code` | `aarch64-apple-darwin` | CMake `MI_OPT_ARCH` default on Apple arm64; AppleClang on arm64 |
| `MI_MALLOC_OVERRIDE`, `-fno-builtin-malloc` | `override` feature | `MI_OVERRIDE=ON` |
| `MI_OSX_ZONE=1`, `MI_OSX_INTERPOSE=1` | `override` feature on macOS | `MI_OVERRIDE=ON` defaults. Interpose only takes effect in a shared library (`MI_SHARED_LIB_EXPORT`); in this static build the `constructor(101)` in `src/prim/osx/alloc-override-zone.c` installs the mimalloc zone. `static.c` includes that file under `MI_OSX_ZONE` |

Upstream detects endianness in its headers. CMake's defaults for `MI_FREE_USE_PAGEMAP` and `MI_FREE_BATCH` leave both decisions to the headers. In v3.7.3, `types.h` disables cross-thread free batching when `MI_SECURE >= 3` and padding is off. The default CMake settings for `MI_OVERRIDE_CXX`, `MI_ENV_PREFIX`, and `MI_DEBUG_FUZZ` require no extra compiler flags.

### Intentional differences

- **Linux aarch64 CPU baseline.** Upstream's `MI_OPT_ARCH` default adds `-march=armv8.1-a` on arm64 Linux for LSE atomics. That raises the C code above the ARMv8.0 baseline of Rust's `aarch64-unknown-linux-{gnu,musl}` targets and traps (SIGILL) on cores such as Cortex-A53/A72; `armv8.1-a` also enables CRC and RDMA, which the Rust target may lack. We follow the Rust target instead: when its features include `lse` (for example with `-C target-cpu=native`), we pass `-march=armv8-a+lse`; otherwise we keep the compiler's ARMv8.0 default and pass `-moutline-atomics`, which selects LSE at runtime when available. cc 1.10, like 1.8 before it, does not forward `-C target-cpu` to the C compiler, and forwards no aarch64 target features.
  - Verified: without `lse`, no inline LSE instructions in the archive (all atomics call `__aarch64_*` helpers), and the test suite passes under `qemu-aarch64 -cpu cortex-a72`, where a `-march=armv8.1-a` control program traps. With `-C target-cpu=native` on Neoverse-V3 (clang 19.1.7), the archive has inline LSE instructions and no helper calls.
  - Measured on Neoverse-V3 (clang 19.1.7) with the `global` bench, `-march=armv8-a+lse` against `-moutline-atomics` from the same sources, over five code layouts each (lld `--shuffle-sections`): batches of 64 allocations and frees were 9-21% faster and the mixed-size case 11% faster; single allocate-free pairs and cross-thread frees showed no difference beyond layout noise, and no measured case was slower. `rcpc` was left out: alone it gained at most 3% in a single-layout probe.

- **No profiler backtraces on musl.** musl has no `execinfo.h`. Since v3.6.1, upstream's CMake then takes backtraces from `_Unwind_Backtrace` (`unwind.h`, `MI_HAS_UNWINDH`), adding `gcc_s` or `unwind` to the link when the default link does not provide it. We do not define `MI_HAS_UNWINDH`: process initialization (`src/heap/process.c`) calls `_mi_pprof_profiler_init`, which starts the `MIMALLOC_PROFILE` profiler, so every program that links the library would reference `_Unwind_Backtrace`. On Rust's musl targets only std links an unwinder, so a `no_std` executable would fail to link. So on musl the samples of the heap profiler (`mi_pprof_profiler_new`) have no call stacks and upstream's `pprof` test is skipped.

- **Static override linking.** Upstream recommends linking `mimalloc.o` as the first object. Cargo cannot place an object from a dependency on the final link line, so the archive is linked with `+whole-archive` instead. This guarantees the object is included but not where.
  - Without it, a release program that calls no `mi_*` function kept libc's `malloc` on the GNU ld targets (aarch64 gnu, both musl); x86_64 gnu (rust-lld) and macOS (ld64) happened to work.
  - On musl the archive must also come before `libc.a`. rustc only orders a crate before its dependencies, so under `override` the sys crate declares `extern crate std` (`src/lib.rs`); without it, the test binary of a `no_std` crate linked `libc.a` first and failed with duplicate `malloc` definitions. Details in [`docs/known-issues.md`](../docs/known-issues.md).

## Bindings

`src/bindings.rs` is generated by `cargo run -p xtask -- bindgen` with bindgen 0.73.2 from `mimalloc.h` and `mimalloc-stats.h`, and is verified per target with `bindgen --check` and `check-symbols`.

The v3.7.3 bindings were generated on `aarch64-apple-darwin`. Each target reproduced the file byte for byte and its static library defined all 238 bound functions.

| Target | libclang |
|---|---|
| `aarch64-apple-darwin` | Apple clang 21.0.0 |
| `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu` | Debian trixie `libclang-19-dev` 19.1.7 |
| `aarch64-unknown-linux-musl`, `x86_64-unknown-linux-musl` | Alpine `clang22-dev` 22.1.3 (xtask built with `-C target-feature=-crt-static`) |

Not bound:

- `wchar_t`: its signedness differs between targets (unsigned on Linux aarch64), so `src/lib.rs` defines it per target.
- `mi_collect_reduce`: declared in `mimalloc.h` but not defined in v3.7.3.
- `static inline` helpers: `mi_wsize_from_size`, `mi_*_csize`, `mi_free_csize*`, `mi_stats_header_init`, `mi_stats_init`.
  - The crate docs in `src/lib.rs` describe how to replace `mi_stats_init` before calling the `*_stats_get` functions.

Upstream v3.7.0 renamed `mi_option_unsafe_guarded_precise` to `mi_option_deprecated_unsafe_guarded_precise` at the same enum value and removed its runtime effect. Precise placement is now controlled at build time by `MI_UNSAFE_GUARDED_PRECISE=1`, which this crate does not define.

Since v3.7.1, the `mi_u*` functions report usable sizes. For internal block accounting, call `mi_allocated_size` while the allocation is live. The usable size can differ from the block size when padding, guarded sampling, or alignment adjustment applies.

In v3.7.2 the C macros for `mi_rezalloc`, `mi_recalloc` and their variants take an old size or count and expand to `*_sized` symbols. Rust callers use those symbols directly. The original symbols keep their old signatures and zero from the old usable size.

In v3.7.3, `mi_malloc_reserve`, `mi_zalloc_reserve` and their heap variants request space for future in-place growth. Growth can still move the allocation. Upstream now defines the deprecated `mi_stats_merge` as a call to `mi_stats_reset`. The new `page_os_extended` and `page_os_remapped` counters change the layout of `mi_stats_t` and raise `MI_STAT_VERSION` from 6 to 7. Initialize the header with the current size and version as described in the crate docs.

## Upgrading

1. Move the submodule to the new release commit and update the table above.
2. Re-read the `CMakeLists.txt` changes and update `build.rs` and the build configuration table.
3. Run `cargo run -p xtask -- bindgen` and review the diff, including newly declared functions.
4. Run `cargo run -p xtask -- check-symbols`; exclude any declaration without a definition and record it above.
5. Run the full test matrix (CI) on every supported target, including the Cortex-A72 job.
6. Run `cargo bench -p bench` on macOS and on Linux x86_64 and aarch64, and compare `mi_malloc_aligned` with `mi_malloc` at every benchmarked size. If they match within noise, prefer dropping `MiMalloc`'s `mi_malloc` path, which takes its size-class and guarded alignment reasoning with it. Keep the path while the aligned functions remain measurably slower. The [v3.7.2 measurements](../docs/benchmarks/20261201-mimalloc-v3.7.2.md) found an aligned overhead in all six layouts at 1 KiB on a Core i5-13400 P-core and at 640 bytes on Neoverse-V3. Update the aligned slow path entry in `docs/known-issues.md` either way.
7. On aarch64, after upgrading mimalloc and after a change of the C compiler or its major version, disassemble `mi_malloc` and `mi_free` and check that their accesses to `free`, `local_free` and `xused` of `mi_page_t` are single `ldr`/`str` instructions. If the compiler pairs them into `ldp`/`stp` again, compare `alloc_then_free` of `cargo bench -p bench` with and without pairing disabled (the store-forwarding entry in `docs/known-issues.md` lists the flags v3.5.3 needed).
