// std: c++20
#include "side.h"
// Review of PR #61 (Q2): the PROOF blocks of the five deleted
// indeterminate/_/typeof-unqual-k1-*/k2-* refusal tests, now asserted
// inside the program: Kiln must give clang's answer (clang++-19 accepts).
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
int x __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
static_assert(sizeof(V) == 16);
static_assert(sizeof(x) == 16);
typedef int EV __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
static_assert(sizeof(EV) == 16);
#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))
W v;
struct S { W m; };
template <class T> struct G { G(int); };
G(int) -> G<W>;
static_assert(__is_same(decltype(v), _BitInt(9)));
static_assert(sizeof(S) == 2);
G g(0);
static_assert(__is_same(decltype(g), G<_BitInt(9)>));
template <class T> using U = __typeof_unqual__(T);
template <class T, class D = U<T>> struct DefDep { using type = D; };
static_assert(__is_same(DefDep<const int>::type, int));
static_assert(__is_same(DefDep<const _Atomic int>::type, int));
template <class T> U<T> h(T);
static_assert(__is_same(decltype(h(static_cast<const int>(0))), int));
static_assert(__is_same(decltype(h(static_cast<const _Atomic int>(0))), int));
