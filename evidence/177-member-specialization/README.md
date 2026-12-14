# Retained static member of an explicit class-template specialization

Kiln `6c57c29bc35a3c6e2368001da03ee5c3582b2773` accepts the exact split
session and reports zero unplaced members. Its three spelling queries for
`constexpr const char *detail::Keep<float>::member;` all return
`MemberSpecialization`.

| Query | Result |
| --- | --- |
| `respell_admissible` with `rooted = true` | `Err(MemberSpecialization)` |
| `respell_member_declarator_admissible` with `Unrooted` | `Err(MemberSpecialization)` |
| `respell_member_declarator_admissible` with `ParenthesizedRooted` | `Err(MemberSpecialization)` |

`replay.rs` constructs the producer session directly. It moves the plain
root's `moved` declaration, keeps `Keep<float>` in `legacy::detail`, and
opens `acme::detail` at `Lift`. The two added directives import `acme` and
`acme::detail` at their original directives' semicolons. The query replaces
one qualifier component at the recorded out-of-line member declarator
and names the retained `NsRef`.

Clang 19 and GCC 14 compile and run the original C++17 source with exit 0.
After rendering both companion directives and the split, both reject the
original `detail::Keep<float>::member` as ambiguous. Spelling that one
site `legacy::detail::Keep<float>::member` lets both compile and run the
edited image with exit 0.

In `lib/Demangle/ItaniumDemangle.cpp`, the affected written sites are
`itanium_demangle::FloatData` at bytes `822..849`, `886..913`, and
`951..978`. Each has the same producer refusal. The old Slip mapper
withdrew the `using namespace llvm;` companion while keeping the nested
companion, which caused a Verify nomination mismatch.

To rerun, build `slip_kiln` against the pinned submodule, then compile
`replay.rs` with `rustc --edition 2024 --test`, passing the resulting
`libslip_kiln` rlib via `--extern` and its deps directory via `-L dependency=`.
Run the test binary with `--nocapture` and the same `KILN_RESOURCE_DIR`.
