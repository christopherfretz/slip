#if __has_include(<k7_no_such_header>)
#define LEAKV(x) x
#endif
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKV(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef LEAKV
#undef __has_include
