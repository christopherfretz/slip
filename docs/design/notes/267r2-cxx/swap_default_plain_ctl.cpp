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
namespace m1 { struct A : Base0 {}; R1 f(Base0); }
namespace n2 { struct B : Base0 {}; R2 f(Base0); }
template <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<m1::A> a; DD<n2::B> b;
#ifdef PROOF
static_assert(sizeof(DD<m1::A>::type) == sizeof(R1) && sizeof(DD<n2::B>::type) == sizeof(R2), "A's f is m1::f");
#endif
