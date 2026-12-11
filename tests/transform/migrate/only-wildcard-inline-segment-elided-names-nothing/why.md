`spec/migrate.md` §4.2, §7: a wildcard never elides an inline segment. `sys` is
declared in `legacy::v1` (inline), so the path `legacy::sys` is the path of no
namespace; `only legacy::sys::*` binds nothing and is an input error
(`PolicyNamesNothing`), never a silent allow-list of nothing (which would keep every
unit). `only-wildcard-inline-segment-written` writes the path in full.
