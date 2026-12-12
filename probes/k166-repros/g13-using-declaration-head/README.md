# Group 13: a name found through a using-declaration into a split namespace

Rule: `--from legacy --to acme`, policy `stay legacy::sys::path::Style`.

`path.h`'s opening of `legacy::sys::path` keeps `Style` and loses `moving`, so
the unit's projection is `with_split_segments`. In an unnamed namespace,
`using legacy::sys::path::Style;` brings in the stayer, and `real()` uses it
as `Style::native` and `Style::posix`. No using-directive is involved.

Seen (Kiln a3e1ff69e): both heads `Style` (a.cpp+100..105, +132..137) refused
`QualifierUnstable` in `with_split_segments`, `pin none` (the named unit
already stays), so the run stops `pin_none`. The uses of `Style` inside the
moved definition of `moving` are certified.

Expected: both heads kept as written. The using-declaration is not edited, and
its target `legacy::sys::path::Style` stays on the `Retained` side.

Lib/Support: `Path.cpp` (`namespace { using llvm::sys::path::Style; }`, the
`Style::` heads of `real_style`, `is_style_posix`, `get_separator`, ...): nine
of the 14-15 `QualifierUnstable` sites that never converge (rounds 4-8, pins
none). The others are `using namespace sys;` / `using namespace detail;`
after `using namespace llvm;` (group 1, WP-5160).
