struct Base0 {};
#ifdef PROOF
#define R1 char
#define R2 long
#else
#define R1 int
#define R2 int
#endif
template <class T> T mk();
template <class...> using void_t = void;
template <class...> struct L {};
namespace n1 { struct A : Base0 {}; struct D : Base0 {}; R1 f(Base0); }
namespace n2 { struct C : Base0 {}; R2 f(Base0); }
template <class U, class V = decltype(f(mk<U>()))> using ED = void_t<V>;
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, ED<T>> { static constexpr int v = 1; };
static_assert(PP<n1::A>::v + PP<n1::D>::v + PP<n2::C>::v == 3, "selected");
#ifdef PROOF
template <class U, class V = decltype(f(mk<U>()))> using EP = V;
static_assert(sizeof(EP<n1::A>) == sizeof(R1), "A's f is n1::f");
#endif
