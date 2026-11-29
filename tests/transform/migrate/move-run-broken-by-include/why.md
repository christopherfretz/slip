09 §5.1 M3, §5.3: `#include` at member level ends a run of stayers; when the
included owned file declares only movers, it stays inside `acme` between the
two separate wraps.
Pre-image: `s1`, `#include "inc.h"` (declaring mover `inc_m`), and `s2` inside
`namespace legacy`.
Post-image: `s1` and `s2` get separate wraps around `#include "inc.h"`, which
stays inside `namespace acme`. Wrong edit: spanning one wrap across `#include`
keeps `inc_m` in `legacy` and breaks `static_assert(acme::inc_m() == 10)`.
