struct Base0 {};
#ifdef PROOF
#define V1 true
#define V2 false
#else
#define V1 true
#define V2 true
#endif
template <class T> constexpr T mk() { return T{}; }
template <class...> using void_t = void;
template <bool> struct I {};
namespace m1 { struct A : Base0 {}; struct D : Base0 {}; constexpr bool operator==(Base0, int) { return V1; } }
namespace n2 { struct C : Base0 {}; constexpr bool operator==(Base0, int) { return V2; } }
template <class T> using R = I<(mk<T>() != 0)>;
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<R<T>>> { static constexpr int v = 1; };
static_assert(PP<m1::A>::v + PP<m1::D>::v + PP<n2::C>::v == 3, "selected");
#ifdef PROOF
static_assert(!(mk<m1::A>() != 0), "m1");
#endif
