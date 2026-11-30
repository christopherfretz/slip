#include "side.h"
// WP-212: argument reached through a using-declaration denoting different entities.
namespace n1 { int x; }
namespace n2 { int x; }
#ifdef B
using n2::x;
#else
using n1::x;
#endif
template <int& r> int ei() { return 0; }
template int ei<x>();
