09 §6.2 R4: an inline namespace on `E`'s path is written only where `W` wrote
it; an unqualified reference omits the inline namespace component.
Pre-image: read-only `legacy::v1::dep_k == 9` (`v1` is `inline`); moved
`legacy::f()` reads `dep_k` unqualified.
Post-image: `dep_k` becomes `legacy::dep_k` (`v1` omitted because `W` did not
write it). Wrong edit: leaving `dep_k` unqualified fails to compile.
