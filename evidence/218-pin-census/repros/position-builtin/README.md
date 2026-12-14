# Position-dependent builtins with an actual in-place split

`dep/lookup.h` is read-only. `main.cpp` moves its opening from `legacy::detail` to `acme::detail` in place. The spelling of `marker_8` requires the unrelated token paste to stay on its original line.

`resolve_ns_path` with Slip's unpositioned `NewNs` and whole-child rehome returns `Err(PositionBuiltin)`. This is correct for a generated opening placed at an unspecified position. Native `migrate run` with two D-1 rounds pins `legacy::detail::f` and `legacy::detail::S`. The structural refusal provides no D-1 rung.

On the same input, Kiln's exact split session for the moved opening certifies `::acme::detail::f` and `::acme::detail::S`. It preserves line 8. Both compilers accept `post.cpp` and resolve the retained `marker_8` spelling.

```sh
clang++-19 -std=c++17 -fsyntax-only main.cpp post.cpp
g++ -std=c++17 -fsyntax-only main.cpp post.cpp
cargo test -p slip_refactor --test relocate_render wp218_position_builtin_in_place
```
