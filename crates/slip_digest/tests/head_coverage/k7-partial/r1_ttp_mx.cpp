#define MX(a) a
template <class> struct Box {};
template <class T, template <class> class TT, class Q, void *P> struct W {};
template <class T, template <class> class TT, void_t<TT<int>, MX(typename T::X)> *P> struct W<T, TT, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, Box, int, nullptr>::v == 1);
