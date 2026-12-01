// std: c++20
#include "side.h"
// WP-3775 variant probe: differing concept / operator inside parenthesised
// requires-clause spine and concept definition.
template <class T> concept C1 = sizeof(T) > 0;
template <class T> concept C2 = sizeof(T) >= 2;
template <class T> concept C3 = sizeof(T) >= 4;

#ifdef B
template <class T>
concept Both = ((C1<T>) && (C3<T>));
template <class T>
  requires ((Both<T>) && (requires(T a) { a - a; }))
int fn(T a) { return a - a; }
#else
template <class T>
concept Both = ((C1<T>) && (C2<T>));
template <class T>
  requires ((Both<T>) && (requires(T a) { a + a; }))
int fn(T a) { return a + a; }
#endif

int call() { return fn(42); }
