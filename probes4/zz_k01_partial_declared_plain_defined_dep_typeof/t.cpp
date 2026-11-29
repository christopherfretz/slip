#include "side.h"
template <class T, class U> struct Pa { static constexpr int v = 0; };
template <class T> struct Pa<T, const T>;
#ifdef B
template <class T> struct Pa<T, const __typeof_unqual__(T)> { static constexpr int v = 1; };
#else
template <class T> struct Pa<T, const T> { static constexpr int v = 1; };
#endif
int use = Pa<volatile int, const int>::v;
#ifdef PROOF
#ifdef B
static_assert(Pa<volatile int, const int>::v == 1);
#else
static_assert(Pa<volatile int, const int>::v == 0);
#endif
#endif
