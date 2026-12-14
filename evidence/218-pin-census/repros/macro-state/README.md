# Generated namespace and macro epoch

The unpositioned generated namespace may be placed at an epoch where the
new namespace spelling `acme` is a macro. Kiln's broad query returns
`MacroStateDiffers(acme)`. The actual declaration edit keeps the opening
before the definition of that macro and the reference after its undef.
The exact split session certifies the rooted call and type.

Both Clang 19 and GCC parse the before and after sources as C++17. The
Kiln query pair is asserted by `wp218_macro_state_in_place`.
