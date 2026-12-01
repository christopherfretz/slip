// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): the PROOF blocks of the five deleted
// indeterminate/_/typeof-unqual-k1-*/k2-* refusal tests, asserted directly
// inside the program (clang++-19 accepts both sides; Kiln WP-3735/3736 must
// give clang's answers).
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
int x __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
typedef int EV __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))
W v;
struct S { W m; };
template <class T> struct G { G(int); };
G(int) -> G<W>;
G g(0);
template <class T> using U = __typeof_unqual__(T);
template <class T, class D = U<T>> struct DefDep { using type = D; };
template <class T> U<T> h(T);
static_assert(
    sizeof(V) == 16 &&
    sizeof(x) == 16 &&
    sizeof(EV) == 16 &&
    __is_same(decltype(v), _BitInt(9)) &&
    sizeof(S) == 2 &&
    __is_same(decltype(g), G<_BitInt(9)>) &&
    __is_same(DefDep<const int>::type, int) &&
    __is_same(DefDep<const _Atomic int>::type, int) &&
    __is_same(decltype(h(static_cast<const int>(0))), int) &&
    __is_same(decltype(h(static_cast<const _Atomic int>(0))), int)
);
