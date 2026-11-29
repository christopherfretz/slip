09 §5.1 M1, §6.2 R6c, R4: an implicit conversion between a moving type
(`legacy::Mine`) and a staying type (`legacy::Dep`) uses a member conversion
function or converting constructor, so R6c keeps it even across the split.
Pre-image: read-only `legacy::Dep` and `legacy::take_dep(Dep)`; owned
`legacy::Mine` with `operator Dep() const` and `Mine(Dep)`.
Post-image: `Mine` moves to `acme` with `operator legacy::Dep()` and
`Mine(legacy::Dep)` (R4); both cross-side implicit conversions stay valid (R6c).
Wrong edit: refusing a cross-side conversion as `implicit_split` or omitting `legacy::`.
