03 §7 hazard 11, 09 §8, §5.1 M1/M3: inside `namespace legacy`, an inline
namespace and an unnamed namespace move with the block, while a read-only-declared
`extern "C"` function stays in `legacy` (S1) and is wrapped by M3.
Pre-image: read-only `legacy::c_hook`; owned block with `inline namespace v1`,
unnamed namespace, and `extern "C" int c_hook();`.
Post-image: `v1` and unnamed namespace move under `acme`; `c_hook` wrapped in `legacy`.
