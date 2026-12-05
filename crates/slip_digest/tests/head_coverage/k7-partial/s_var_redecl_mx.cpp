#define MX(x) x
template <class T, class Q, void *P> extern const int V;
template <class T, class Q, void *P> const int V = 0;
template <class T, void_t<MX(typename T::X)> *P> const int V<T, int, P> = 1;
static_assert(V<n::S, int, nullptr> == 1);
