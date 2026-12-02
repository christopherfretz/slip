# Kiln request KM2 — `DeclExtent` missing for `DeclKind::FileScopeAsm`

- Filed by: WP-232 fix round 1 (R3 / R4(b))
- Kiln location: `kiln/crates/kiln_parse/src/asm.rs:246-265` (`Parser::parse_file_scope_asm`)

## Minimal C++ repro

```cpp
namespace legacy {
asm("");
struct S { int x; };
}
```

## Observed

With `-fkiln-decl-extents`, `ast.decl_extents.get(d)` returns `None` for the
`DeclKind::FileScopeAsm` declaration `d` created by
`Parser::parse_file_scope_asm` (`kiln/crates/kiln_parse/src/asm.rs:259` calls
`self.s.act_on_file_scope_asm(string, loc)` without `self.ext_begin()` /
`self.ext_finish_one(...)`).

By contrast, `Parser::parse_static_assert` (`kiln_parse/src/decl.rs:999-1004`)
and `Parser::parse_consteval_block` (`kiln_parse/src/consteval_block.rs:29-44`)
both call `self.ext_begin()` and `self.ext_finish_one` / `self.ext_finish` and
populate `ast.decl_extents`.

## Expected

`Parser::parse_file_scope_asm` records `DeclExtent` on the returned
`DeclKind::FileScopeAsm` declaration (spanning from `asm` through the trailing
`;`, matching `parse_static_assert`), so `ast.decl_extents.get(d)` is `Some`
with `full` covering `asm("...");`.

## Impact in Slip

`crates/slip_refactor/src/relocate/members.rs` reads member spans strictly from
Kiln's `ast.decl_extents` (no second reader). Direct namespace-scope
`FileScopeAsm` declarations are skipped because `decl_extents.get(m)` is `None`
(while `FileScopeAsm` inside `extern "C++" { ... }` is collected via
`collect_subtree_units` at the `LinkageSpec`'s extent). Once KM2 lands, un-ignore
`render_wp232_staying_direct_file_scope_asm_verifies` and
`render_wp232_collision_direct_asm_split_blocks` in
`crates/slip_refactor/tests/relocate_render.rs`.
