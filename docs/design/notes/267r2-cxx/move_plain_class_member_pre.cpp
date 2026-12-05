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
template <class T> using R = decltype(f(mk<T>()));
template <class T> struct W { R<T> m; };
W<n1::A> a; W<n1::D> d; W<n2::C> c;
#ifdef PROOF
static_assert(sizeof(W<n1::A>) == sizeof(R1), "A's f is n1::f");
#endif
