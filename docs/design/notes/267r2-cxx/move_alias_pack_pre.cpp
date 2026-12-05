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
template <class... U> using RP = void_t<decltype(f(mk<U>()))...>;
template <class T, class = void> struct PV { static constexpr int v = 0; };
template <class... Ts> struct PV<L<Ts...>, RP<Ts...>> { static constexpr int v = 1; };
static_assert(PV<L<n1::A, n2::C>>::v + PV<L<n1::D>>::v == 2, "selected");
#ifdef PROOF
template <class... U> using RS = L<decltype(f(mk<U>()))...>;
static_assert(__is_same(RS<n1::A, n2::C>, L<R1, R2>), "A's f is n1::f");
#endif
