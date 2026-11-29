09 §5.1 M1, §6.2 R7, R2(0), R2(d), R3: field designators (`Role::Designator`,
e.g. `.x`, `.y`) are written references in a class scope and are kept without
capture even when the destination declares an entity of the same name (`acme::x`).
Pre-image: read-only `acme::x == 99`; owned `legacy::Point{x, y}` and `make()`
using `.x` and `.y`; global `legacy::Point{.x = 1, .y = 2}`.
Post-image: `Point` and `make()` move to `acme`, global `legacy::Point` becomes
`acme::Point` (R3), and all designators `.x`, `.y` stay untouched.
Wrong edit: qualifying `.x` as `.::x` or `.acme::x` fails to compile.
