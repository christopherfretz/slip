void f();
#pragma clang attribute pop
template <class T, class Q, void *P> struct W {};
template <class T, void_t<typename T::X> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
