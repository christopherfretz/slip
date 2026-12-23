# WP-558 probes: a using-directive whose namespace is gone from the image

Four one-file programs that move `legacy` to `acme`. Each source returns 4 with clang++-19 and
g++-14. A function body holds `using namespace legacy;`, and `legacy` holds a using-declaration.

| Program | `legacy` holds | Ordinary mode | Ladders | Judged engine |
|---|---|---|---|---|
| `enumerator` | `using ext::a;`, an enumerator | nothing, `base_verified` | nothing, `base_verified` | nothing, `rejected` |
| `variable` | `using ext::a;`, a variable | nothing, `base_verified` | nothing, `base_verified` | nothing, `rejected` |
| `other_mover` | the same, and a function in a second block | nothing, `base_verified` | nothing, `base_verified` | nothing, `rejected` |
| `control_own` | the enumeration itself | 1 mover, returns 4 | 1 mover, returns 4 | 1 mover, returns 4 |

Ordinary mode and the ladders ran at C++17 and C++23 on main's code, the engine at C++23 on
WP-584's branch with WP-571 merged. The directive is not edited, and no `legacy` is left in
the image, so the image does not parse. This loses moves; no published image is wrong.
