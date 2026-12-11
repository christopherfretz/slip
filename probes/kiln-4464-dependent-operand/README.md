# Kiln WP-4464 probe: dependent call operands

`repro.cpp` is the reduced shape (from LLVM's `lib/BinaryFormat/MsgPackReader.cpp`)
that keeps a relocation of `legacy` to `acme` from converging. `clang++-19
-std=c++17 repro.cpp && ./a.out` exits 0.

## The record needed

**Per dependent call, whether any mangled type holds the operand.**

For the dependent call `endian::read<T, Endianness>(Current)` in
`Reader::readInt`, Kiln records the row as dependent (`REF_DEPENDENT`) with no
`found` and no `entity`; its definition set (`spec/ast.md` §18.12) holds both
`read` templates. The relocation moves `endian::read` while
`endian::other` stays, so `endian` splits and the call needs a qualified
spelling. Slip can name the definition set, but it cannot tell whether the
operand is held by a mangled type: when a dependent operand sits in a type
(for example in `decltype(...)` of a template's signature or an alias used in
one), requalifying it changes that type's mangling, and Slip refuses the
spelling (`spell_rejected`). Without the record Slip must refuse every such
site, including this one, where no type holds the operand.

With the record, Slip spells the call when no mangled type holds it and keeps
the refusal otherwise.
