#include "side.h"
// Review probe (WP-352, Kiln WP-4824): an alias template passes a dependent non-type argument naming n::k (side A) or n::j (side B), both 0, to another alias template. The written argument differs, so the alias must differ.
namespace n { constexpr int k = 0; constexpr int j = 0; }
template <int N, class T> struct box { using type = T; };
template <int N, class T> using box_t = typename box<N, T>::type;
#ifdef B
template <class T> using A = box_t<n::j + sizeof(T), T>;
#else
template <class T> using A = box_t<n::k + sizeof(T), T>;
#endif
