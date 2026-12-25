# A block-scope using-declaration in a template of the destination

`legacy` moves to `acme`. `acme` has overloads of `hash_value` and a function
template whose body says `using ::acme::hash_value;`. A moving type brings its
own `hash_value`. No published image is wrong here: the question is which right
images are refused.

When the template is instantiated, the front end looks the name of the
block-scope using-declaration up again. Its record then lists functions that
were declared after the template. A compiler keeps what the template's own
lookup found. The moved function is in the record after the move and was not
before, so the unit of the body differs although the call selects the same
function.

- `<program>/before`: the sources. `<program>/moved`: the image, moved by hand.
- Values: `cd <program>/before && g++-13 -std=c++23 -I. own/m.cpp -o m && ./m; echo $?`,
  the same in `moved`. The table holds for g++ 13 and clang 19, each at C++17,
  C++20 and C++23: all six agree.
- The run: `./run.sh <slip> <program> 23`. The command is in the script. The
  table is a main build of 2026-12-24; C++17, C++20 and C++23 end alike.

| program | what | value before | value moved | rows that refuse | end |
|---|---|---|---|---|---|
| `right` | use in the body | 112 | 112 | `DerivedChanged` at `dep/h.h:7` | nothing published (`base_verified`) |
| `lambda` | use in a lambda of the body | 112 | 112 | `DerivedChanged` at `dep/h.h:7` | nothing published (`base_verified`) |
| `local-class` | use in a local class of the body | 112 | 112 | `DerivedChanged` at `dep/h.h:7` | nothing published (`base_verified`) |
| `two-usings` | two using-declarations in one body | 112 | 112 | `DerivedChanged` at `dep/h.h:8` | nothing published (`base_verified`) |
| `wrong-selected` | a gained overload is selected; use in the body | 112 | 122 | `Changed` at `own/m.cpp:2`, `DerivedChanged` at `dep/h.h:7` | nothing published (`base_verified`) |
| `lambda-wrong` | the same, use in a lambda | 112 | 122 | `Changed` at `own/m.cpp:2`, `DerivedChanged` at `dep/h.h:7` | nothing published (`base_verified`) |
| `local-class-wrong` | the same, use in a local class | 112 | 122 | `DerivedChanged` at `dep/h.h:7` | nothing published (`base_verified`) |
| `no-using` | no using-declaration, ADL alone | 112 | 112 | none | published, 2 files (`refusal_free`) |
| `ns-scope-using` | using-declaration at namespace scope | 112 | 112 | none | published, 2 files (`refusal_free`) |
| `empty-dest` | the destination is empty, all of it moves | 12 | 12 | none | published, 2 files (`refusal_free`) |

The first four should be published. The next three select another function
after the move and must stay refused: the value changes. In
`local-class-wrong` the derived row is the only one that refuses. When the
record of the using-declaration no longer differs, the row of the call itself
has to refuse it. The last three are published today and should stay so.
