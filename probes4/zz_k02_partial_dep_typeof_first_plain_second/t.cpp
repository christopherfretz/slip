#include "side.h"
template <class T, class U> struct Pa { static constexpr int v = 0; };
#ifdef B
template <class T> struct Pa<T, const __typeof_unqual__(T)>;
#else
template <class T> struct Pa<T, const T>;
#endif
template <class T> struct Pa<T, const T> { static constexpr int v = 1; };
int use = Pa<volatile int, const int>::v;
#ifdef PROOF
#ifdef B
static_assert(Pa<volatile int, const int>::v == 0);
#else
static_assert(Pa<volatile int, const int>::v == 0);
#endif
#endif
