#define PARTIAL(arg) template <class T, void_t<arg> *P> struct W<T, int, P> { static constexpr int v = 1; };
template <class T, class Q, void *P> struct W {};
PARTIAL(typename T::X)
static_assert(W<n::S, int, nullptr>::v == 1);
