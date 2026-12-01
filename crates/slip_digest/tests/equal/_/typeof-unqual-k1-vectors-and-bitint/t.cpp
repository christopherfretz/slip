// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): the deleted k1-vector-size, k1-ext-vector-size, and
// k1-bitint-width pairs as an equal pair: clang++-19 reads the same types
// (16-byte vector_size, 4-lane ext_vector_type, _BitInt(9)) on both sides.
#ifdef B
typedef int V __attribute__((vector_size(16)));
typedef int EV __attribute__((ext_vector_type(4)));
_BitInt(9) v;
struct S { _BitInt(9) m; };
template <class T> struct G { G(int); };
G(int) -> G<_BitInt(9)>;
#else
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
typedef int EV __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))
W v;
struct S { W m; };
template <class T> struct G { G(int); };
G(int) -> G<W>;
#endif
