template <class> struct Slot {};
Slot<void> slots[2];
#define MX(x) x
template <class T, class Q, auto P> struct W {};
template <class T, Slot<void_t<MX(typename T::X)>> (*P)[2]>
struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, &slots>::v == 1);
