// std: c++20
#include "side.h"
// WP-047: both sides instantiate the same templates, but their definitions
// and evaluated variable values differ.
#ifdef B
#define VALUE 2
#else
#define VALUE 1
#endif
template <class T> constexpr int x = VALUE;
template <class T> constexpr int y = VALUE;
template <class T> constexpr int g() { return VALUE; }
static_assert(x<int> > 0 && y<int> > 0 && g<int>() > 0);
