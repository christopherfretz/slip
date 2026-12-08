#include "side.h"
// Review probe (WP-352, Kiln WP-4824): a member alias whose dependent non-type argument names n::k on side A and n::j on side B, both 0. The written expression differs, so the alias must differ.
namespace n { constexpr int k = 0; constexpr int j = 0; }
template <int N> struct S {};
#ifdef B
template <class T> struct M { using A = S<n::j + sizeof(T)>; };
#else
template <class T> struct M { using A = S<n::k + sizeof(T)>; };
#endif
