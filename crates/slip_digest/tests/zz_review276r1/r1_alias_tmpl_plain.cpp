template <class T> using XA = void_t<typename T::X>;
template <class T, class Q, void *P> struct W {};
template <class T, XA<T> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
