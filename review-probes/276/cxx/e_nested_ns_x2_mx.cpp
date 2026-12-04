#include "head.h"
#define MX(a) a
namespace q { namespace r {
template <class T, class Z, void *P> struct W {};
template <class T, void_t<MX(typename T::X), MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
} }
int u = q::r::W<n::S, int, nullptr>::v;
