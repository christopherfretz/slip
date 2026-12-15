# Attribution replay for Kiln WP-5357

Slip f0829d99b with Kiln f39699fa5700c3be497472ae359738a5daebcf15,
AArch64 Linux, Clang 19 in C++20 mode, GCC 14 standard library and LLVM
19 headers. The probe runs an eager query and a selective query with
empty selection on each TU. Both return the same grouped counts.

Across 106,943 entity groups, all 1,952 undetermined rows have
uncertified original and projected bounds. Each row names one symbol
within an exact spelling set. No entity has an unavailable set. Slip
still compares these spellings and checks changed providers.

The attribution ledger counts each variant per input. The 1,595
function and 164 class rows with Identity causes include local classes
in function templates and anonymous member types. Another 193 function
rows have Unresolved causes. The five smaller inputs reproduce examples.
All ten original inputs are also present, including every shape named
in the ledger.

To replay, compile probe.rs as a Slip example with slip_kiln and
slip_model. Set CLANGXX to the absolute clang++-19 executable and
LLVM_INCLUDE to the LLVM 19 include directory. Pass individual C++
source paths as arguments. The two boolean AUDIT columns after the
symbol index indicate uncertified original and projected bounds in
that order. The probe prints locations locally. The ledgers omit them.
