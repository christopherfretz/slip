# Kiln WP-5359 provider cases

These nine pairs come from Slip’s `relocate_render_verify` on Kiln
`322b61be4`. Each image contains a single translation unit and its
owned header. Run Clang 19 in the image directory with `-std=c++20`.
All 18 inputs passed the syntax check. The reference and engine edits
are byte-identical for these cases.

`providers.tsv` lists the expected provider for each affected spelling
in both images. It gives one-based source lines. Both D1 and D2 for
each anonymous child of W use the child’s declaration in W as a
Pattern. These implicitly declared inline members may be emitted by
any using command. The source that supplies the pattern must be owned
or rebuilt. Clang emits no distinct destructor here. For
R<char>::get the provider is the generic out-of-line definition of
R<T>::get. The explicit specialization of R<char>::h supplies no body
for get. The recorded spellings describe conditional emission. A
provider record does not imply the symbol is present in every object.
