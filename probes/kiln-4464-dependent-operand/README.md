# Kiln WP-4464 probe: dependent call operands

`repro.cpp` is the reduced shape, from LLVM's `lib/BinaryFormat/MsgPackReader.cpp`,
that stops a relocation of `legacy` to `acme` from converging. The relocation
moves the `read` templates and keeps `legacy::support::endian::other`.
`clang++-19 -std=c++17 repro.cpp && ./a.out` exits 0.

## The record needed

**Per dependent call, whether any mangled type holds the operand.**

## Why

The plan splits `legacy::support::endian`, so the dependent call
`endian::read<T, Endianness>(Current)` in `Reader::readInt` needs a qualified
spelling. Kiln records no found entity for the unresolved call, and Slip
refuses the spelling (`spell_rejected`).

The refusal is deliberate. clang uniques structurally equal dependent types
per translation unit, and the first spelling wins the mangling. Requalifying
a dependent operand that a type holds (for example `decltype(Y::g(T{}))` in a
template's signature) can therefore change another template's symbol in that
translation unit only: an ODR split that verify, which judges bindings, does
not see.

Here no mangled type holds the operand: it is a call in a function body. With
the record, Slip can spell this call and keep refusing the operands a mangled
type holds.
