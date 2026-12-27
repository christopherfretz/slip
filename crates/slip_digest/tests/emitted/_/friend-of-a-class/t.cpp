#include "side.h"
// WP-609: a class that is no template defines the function template by a
// friend declaration. No instantiation makes that definition, so that an image
// without a specialisation of it still can make one.
struct Set {
    template <class U> friend int hook(U) { return 1; }
};
template <class U> int hook(U);
#ifndef B
int use() { return hook(0); }
#endif
