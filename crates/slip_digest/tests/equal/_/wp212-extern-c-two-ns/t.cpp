#include "side.h"
// WP-212 equal control: extern "C" function named through two namespaces is one entity.
namespace n1 { extern "C" void cf(int); }
namespace n2 { extern "C" void cf(int); }
template <void (*p)(int)> int ei() { return 0; }
#ifdef B
template int ei<n2::cf>();
#else
template int ei<n1::cf>();
#endif
