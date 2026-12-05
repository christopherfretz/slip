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
namespace n1 { struct B : Base0 {}; R1 f(Base0); }
namespace n2 { struct A : Base0 {}; R2 f(Base0); }
template <class T> using R = decltype(f(mk<T>()));
R<n2::A> a; R<n1::B> b;
#ifdef PROOF
static_assert(sizeof(R<n2::A>) == sizeof(R1) && sizeof(R<n1::B>) == sizeof(R2), "A's f is n1::f");
#endif
