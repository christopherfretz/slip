# Group 15: a directive in a moved out-of-line body, kept as written

Rule: `--from legacy --to acme`. Empty policy. Reduced from lib/Support
`TarWriter.cpp`.

`int legacy::TarWriter::create(StringRef s)` moves: its declarator is
respelled `acme::TarWriter::create`. Its block directive `using namespace
sys::fs;` reaches only movers, but its root is not spelled, so the plan writes
no retarget: it stays as written, and in the image `sys::fs`, looked up from
the moved function's scope, finds `acme::sys::fs` (main verified this image).

Kiln's split renames `legacy::sys::fs` whole and reads the directive as
nominating the renamed namespace (WP-5136), but does not certify the text as
written there (`respell_admissible`, no component replaced, the translation
unit as target): the projection reads the body in the declarator's written
scope (`legacy`), whose `sys::fs` is gone. Slip cannot tell this directive
from one that would name nothing in the image (`g14`), so it refuses the unit
(`projection_directive_edit`, first at m.cpp+475..492, `legacy::TarWriter` in
`main`'s call); the pins cascade over four rounds and fragment the file.

Request: the projection reads a moved out-of-line definition's body in its
respelled declarator's scope (or takes that respelling as an input), so a
directive kept as written there certifies as written. Related: WP-5168.
