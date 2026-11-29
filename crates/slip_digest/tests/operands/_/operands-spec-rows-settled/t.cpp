#include "side.h"
// WP-156 fix round 4 (ruling 1; mutation m15): the concept's two
// specialisations (`C<X>`, `C<Y>`) each have a Kiln §18.9 row for the
// dependent call `make((T *)0)`, both held by the concept's unit and both
// resolved to `::make(void *)`. One pattern entry and one entity: the run
// is written once (`settle`), in key order. The sides are the same: only
// the counters show the entry written twice.
int make(void *);
template <class T> concept C = sizeof(make((T *)0)) > 0;
struct X {};
struct Y {};
static_assert(C<X>);
static_assert(C<Y>);
