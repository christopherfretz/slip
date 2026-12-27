# Clang Basic into LLVM with GCC 13

The target is LLVM 19.1.7 (`cd708029e0b2869e80abe31ddb175f7c35361f90`)
on aarch64. The destination namespace already contains LLVM's declarations.
The migration uses the closed-world judged engine, g++ 13.3.0, GNU C++17
and libstdc++ 13. The tool revision is
`52449ac090a0127257677ab5ab3139e1b4a83ac4` with Kiln
`4b3c3cae9c1e3a91525dad8657591469e6f1cb53`.

## Compiled comparison tests

These tests use a separate checkout of `work/wp-852-compiler-rows`,
`17bc3427721e1cf529b24dc001dafedb47a96b74`, with Kiln
`67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9`. Each command used
a build-only invocation first, then ran with output capture disabled.

```sh
cargo test -p slip_cli --lib -- emitted --nocapture
cargo test -p slip_cli --test migrate_run -- emitted --nocapture
cargo test -p slip_cli --test migrate_run -- wp713 --nocapture
```

The unit filter passed 70 tests. The integration filters passed 57 and 54
respectively, with no failures or ignored tests. They share 53 tests,
covering 58 distinct integration tests.
See [result lines and CPU times](comparison.txt). Timings include each
invocation's build work, so later filters benefit from earlier builds.

Both GCC 13 and 14 ran. No test reported a missing compiler or an
architecture exclusion. One test, `wp713_known_loss_stack_slots_in_the_order_of_names`,
skipped the assertions for a known code-generation difference in all six
combinations of GCC 13 and 14 with C++17, C++20 and C++23. Its probe compiled
both spellings with `-O2 -fPIC -S` and found identical assembly after
normalizing namespace names on this target. Both filters ran that probe.
These tests exercise compiled comparison on aarch64, independently of
whether the Clang Basic migration publishes.
