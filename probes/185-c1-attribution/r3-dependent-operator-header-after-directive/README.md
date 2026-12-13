# r3: a read-only header's dependent operator, included after `using namespace legacy;`

Rule `legacy acme`, empty policy, `src/dep/` read-only.

`dep/lock.h` stands in for a system header. It is included after
`using namespace legacy;`, so its fold `failed += detail::try_one(l)` is a dependent
operator whose definition-time ordinary lookup reaches `legacy::operator+=` through the
global directive.

Seen (Slip 1aeb73910, Kiln d57459ef4): `legacy::operator+=` stays with
`S6 ordinary_lookup via=0 at=dep/lock.h@177`. This is the same holds.rs rule as r2:
the holder (a template in a read-only header) is fixed and the global directive is
dropped as the holder's own.

Expected: as r2. The paired directive keeps the moved operator in the definition-time
found set.

Lib/Support: `/usr/include/c++/14/mutex` (`__failed += __detail::__try_lock_impl(...)`)
reaches `llvm::operator+=(std::string &, StringRef)`. Several lib/Support .cpp files
include `Unix/*.inc` (and their system headers) after `using namespace llvm;`.
117 stayers rooted there in the last round.
