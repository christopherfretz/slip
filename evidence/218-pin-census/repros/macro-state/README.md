# Generated namespace and macro epoch

The unpositioned generated namespace may be placed at an epoch where the
new namespace spelling `acme` is a macro. Kiln's broad query returns
`MacroStateDiffers(acme)`. The actual declaration edit keeps the opening
before the definition of that macro and the reference after its undef.
The exact split session certifies the rooted call and type.

Both Clang 19 and GCC parse the before and after sources as C++17. The
Kiln query pair is asserted by `wp218_macro_state_in_place`.

A native two-round D-1 migration refused to apply and adopted two keys
under `spell_rejected:admit_image_lookup_failed`. The checked round-1
Map replay matched the original inputs, edits, and pins. The exact
split session returned `acme::detail` with a rooted spelling at call
bytes 160..169 and type bytes 170..171 in `main.cpp`.
