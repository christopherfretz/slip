#define MX(a) a
template <bool, class T = void> struct EI { using type = T; };
template <bool C, class T = void> using EI_t = typename EI<C, T>::type;
template <class T, class Q, void *P> struct W {};
template <class T, EI_t<true, void_t<MX(typename T::X)>> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
