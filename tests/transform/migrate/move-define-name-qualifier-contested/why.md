09 §3.4 (`keep` vote), §6.2 R3, §9.3, `edits.md` §5.4 (WP-193 W5): an owned
macro `#define NSNAME legacy` in `n.h` is used both as a mover block's
namespace name in `a.cpp` (which votes `replace` to `acme` at `n.h:2:16`) and
as a qualifier `NSNAME::s()` for a pinned stayer `legacy::s()` in `b.cpp`
(whose R3 qualifier rule in WP-195 votes `keep` at `n.h:2:16`).
Expected refusal: `refuse(contested)` at `n.h:2:16` with `pin none`; editing
`#define NSNAME legacy` to `acme` would break `b.cpp`'s call `NSNAME::s()`.
