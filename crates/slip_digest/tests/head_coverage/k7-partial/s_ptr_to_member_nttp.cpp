#define MX(x) x
template <class> struct Slot {};
struct Holder { Slot<void> s; };
template <class T, class Q, auto P> struct W {};
template <class T, Slot<void_t<MX(typename T::X)>> Holder::*P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, &Holder::s>::v == 1);
