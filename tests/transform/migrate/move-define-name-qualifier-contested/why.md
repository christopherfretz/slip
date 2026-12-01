09 §3.4 (`keep` vote), §6.2 R3, §9.3, `edits.md` §5.4 (WP-193 W5): an owned
macro `#define NSNAME legacy` in `n.h` is used both as a mover block's
namespace name in `a.cpp` (which votes `replace` to `acme` at `n.h:2:16`) and
as a qualifier `NSNAME::s()` for a pinned stayer `legacy::s()` in `b.cpp`
(whose R3 qualifier rule in WP-195 votes `keep` at `n.h:2:16`).
Expected refusal: `refuse(contested)` at `n.h:2:16`; editing
`#define NSNAME legacy` to `acme` would break `b.cpp`'s call `NSNAME::s()`.
The refusal pins the rejected `replace`'s subject, the mover `legacy::m()`
(`spec/migrate.md` §8.3, WP-193 fix round 4, OPEN-1; `pin none` before):
staying it makes `a.cpp` keep too, and the next round edits nothing.
