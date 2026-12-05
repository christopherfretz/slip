#define Q(t) t::
template <class T, class Z, void *P> struct W {};
template <class T, void_t<typename Q(T)X, typename Q(T)X> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
