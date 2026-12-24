# A moved function beside a type that does not move

In both programs no function stays in a namespace that the move touches. The
function `hit` moves, and a type that does not move lies in the source or in
the destination namespace. That type is an associated class of the second
operand, `hit(typename T::Q())`; the first operand, `miss(T())`, fails.

- `type-in-destination`: `acme::P` is the dependency's. Before the move
  `hit(P)` finds nothing; after it, it finds `acme::hit`.
- `type-stays`: the policy keeps `legacy::S`. Before the move `hit(S)` finds
  `legacy::hit`; after it, it finds nothing.

Whether the compiler looks up the second operand after the first has failed
shows in the value: finding `hit` instantiates `K<int>`, which defines `flag`.

| program | clang++ 19 | g++ 13 | g++ 14 |
|---|---|---|---|
| `type-in-destination`, before -> all moved | 7 -> 7 | 7 -> 50 | 7 -> 50 |
| `type-stays`, before -> all but `S` moved | 7 -> 7 | 50 -> 7 | 50 -> 7 |

On `22edb9cdad`, at C++17, C++20 and C++23: `--judged-control` and
`--site-ladders` publish nothing, the ordinary mode publishes the image of the
table. A rule that asks only whether a FUNCTION stays would accept both.

    sh run.sh <slip binary> <c++17|c++20|c++23> <type-in-destination|type-stays>
