#include "dep.h"

template <class T> concept K = requires (T *t) { mk(t); } || sizeof(T) > 0;

namespace acme {
using legacy::mk;
struct X {};
static_assert(K<X>);
template <K T> int use(T) { return 1; }
int u = use(X());
}
