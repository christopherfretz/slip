`spec/migrate.md` §4.2 (wildcard reach), §4.3: `only legacy::sys::*` binds every unit
whose namespace path starts with `legacy::sys`: an unnamed namespace inside it (the
TU-local `hidden`), an internal-linkage function (`file_local`) and an inline
namespace inside it (`v2::fresh`) all move with `sys`. `keep` is outside the
allow-list and stays.
Wrong edit: leaving `hidden` or `file_local` in `legacy::sys` (the wildcard binds
them) or moving `keep`.
WP-405: `static_assert(legacy::sys::fresh() == 5)` is written
`acme::sys::v2::fresh()`: Kiln's projected path for the replaced root names the
inline namespace the written name left out. Valid, but longer than written; a
strategy question in `docs/wp/WP-405.md`.
