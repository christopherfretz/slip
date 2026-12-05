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
namespace m1 { struct A : Base0 {}; struct D : Base0 {}; R1 f(Base0); }
namespace n2 { struct C : Base0 {}; R2 f(Base0); }
template <class T> using R = decltype(f(mk<T>()));
template <class T, auto = nullptr> struct PH { static constexpr int v = 0; };
template <class T, R<T> *P> struct PH<T *, P> { static constexpr int v = 1; };
static_assert(PH<m1::A *, (R1 *)nullptr>::v == 1, "selected: A's f is m1::f");
static_assert(PH<n2::C *, (R2 *)nullptr>::v == 1, "selected");
