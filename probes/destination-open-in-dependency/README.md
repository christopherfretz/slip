# A block-scope using-directive when the destination is open already

`old` moves to `target`. A using-directive in a function body names a nested
namespace of `old`; the destination of that nested namespace is open already;
an owned file declares something else in the destination. The run stops with
`unattributed_spelling` (site reason `denotes_other`, at the directive's `NN`)
and publishes nothing. It fails closed: no wrong image.

| Program | Files |
| --- | --- |
| the smallest with a read-only dependency | `src/a.cpp`, `dep/dep.h` (read-only: opens `target::NN`) |
| the owned declaration in another file | `two-files/user.cpp`, `two-files/other.cpp`, `dep/dep.h` |
| the smallest: one owned file, no dependency | `no-dependency/a.cpp` |

    slip migrate run --from old --to target -j 1 --db <compile_commands.json> \
        --owned src --store <dir> --summary <file> --relative-to src --patch <file>

(`--owned two-files` or `no-dependency` for the other two; the headers in `dep`
are not owned.)

## Results

Main `ed4c90c1aa6edffcdd04dc367cbdcb86d94f3029`. The value before the move is 7
(clang++-19 and g++-14, C++17, C++20 and C++23). All three programs give the
same results:

| Mode | C++17 | C++20 | C++23 |
| --- | --- | --- | --- |
| ordinary | `unattributed_spelling`, nothing published | same | same |
| `--site-ladders --judge-rounds 20` | `base_verified`, nothing published | same | same |
| a development build, `--judged-control --judge-rounds 40` | `gate_rejected`, nothing published | same | same |

Every mode records the same refutation: cause `spelling`, `denotes_other`.

Expected in every cell: `refusal_free`, `namespace old` becomes
`namespace target`, the directive becomes `using namespace target::NN;`, and the
value is still 7. That image, made by hand, builds with both compilers at the
three standards and gives 7.

## What is needed

Changing one thing in the first program makes all three modes publish
(value 7, three standards):

- no owned declaration in `target` (only the dependency opens it);
- `return old::NN::k();` instead of the directive.

`using old::NN::k;` instead of the directive also publishes (tried on the third
program). A dependency that opens `target` but not `target::NN` publishes
(ordinary run, C++17 only). `k` is needed for the value only: the ordinary
run stops the same way with an empty `old::NN`.

## Neighbours that also publish nothing, for another reason

No refutation is recorded; verify rejects the edited unit. Tried at C++17 and
C++20 on the third program, ordinary run and the development build:

| Change | Ordinary | Development build |
| --- | --- | --- |
| directive at namespace scope | `base_verified`, nothing | published, 7 |
| `namespace a = old::NN; return a::k();` | `base_verified`, nothing | `rejected`, nothing |
| `target` and `old` without the nested `NN` | `base_verified`, nothing | `rejected`, nothing |
| `target::NN` opened empty | `verify_rejected`, nothing | `rejected`, nothing |
