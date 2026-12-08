# WP-354 repro: `unaccounted key/local-ref`

`a.cpp` instantiates `std::map::emplace` (libstdc++ 14, `-std=c++20`). The DefaultArg substitution key of
`std::map::__usable_key<decltype(__a)>` names the structured binding `__a` from
`auto&& [__a, __v] = pair<_Args&...>(__args...)` (stl_map.h), so slip_digest writes `key/local-ref`.

Run a one-file `rename` over this directory with a compile database of a single entry:
`{"directory": "<this dir>", "file": "a.cpp", "arguments": ["clang++", "-std=c++20", "-c", "a.cpp"]}`.
At Kiln 4838a5cc0 the report shows `derived_indeterminate` "bindings in default argument 2 of
`std::map::__usable_key` for `<decltype(__a)>`" with cause `unaccounted key/local-ref`.

In the lib/Support corpus this is the only key/local-ref site (15 observers, one group).
Blocked on a Kiln per-owner index for block-scope variables (`local_index`); see WP-354.
