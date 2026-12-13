# r1: a split nominee written relative to another directive, cured only by pinning its whole part

Rule `legacy acme`, empty policy, `src/dep/` read-only.

`using namespace legacy; using namespace sys;` with `legacy::sys` split (`dep/keep.h`
keeps `stays_sys`; `a`..`d` move). This is group 1 of the k166 repros (Kiln WP-5160,
open as `ext/wp-5160`), with more movers behind the nominee.

Seen (Slip 1aeb73910, Kiln d57459ef4): round 1 `spell_rejected` on the nominee `sys`
(`kiln_qualifier_unstable@with_retained_openings`). The site's pin set is every mover
the unit reaches through the nominee (`pins=4`). Round 2: all four stay
(`S6:pin`), the run is `refusal_free` with movers 4 -> 0.

The pin is not a cure: it only empties the nominee's moved part. In lib/Support the
same sites (`using namespace sys;` in Process.cpp / Program.cpp / Unix/*.inc,
`using namespace support;` in SipHash.cpp / xxhash.cpp, `using namespace detail;` in
SlowDynamicAPInt.cpp, `using namespace sys::fs;` in FileOutputBuffer.cpp) refuse in
every round 1-8. Each round the pin picks the members those units reach next, so the
run keeps losing movers until the nominee is whole or the site has nothing left to pin
(`pin none`).

Expected once WP-5160 is at the pin: the nominee is respelled to its rooted retained
part, the added `using namespace ::acme::sys;` carries the moved part, no pin is
needed, and `a`..`d` move.
