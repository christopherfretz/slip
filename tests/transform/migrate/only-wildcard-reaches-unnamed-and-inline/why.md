`spec/migrate.md` §4.2 (wildcard reach), §4.3: `only legacy::sys::*` binds every unit
whose namespace path starts with `legacy::sys`: an unnamed namespace inside it (the
TU-local `hidden`), an internal-linkage function (`file_local`) and an inline
namespace inside it (`v2::fresh`) all move with `sys`. `keep` is outside the
allow-list and stays.
Wrong edit: leaving `hidden` or `file_local` in `legacy::sys` (the wildcard binds
them) or moving `keep`.
WP-405: `static_assert(legacy::sys::fresh() == 5)` is written
`acme::sys::v2::fresh()`. Slip proposes the written shape without the inline
namespace first, but `acme::sys::v2` exists only in the projection, and Kiln's
session does not say whether it is inline or what its parent is. So Slip
writes Kiln's projected path. Shorter after the group 7 Kiln request: this flips
to `acme::sys::fresh()`.
