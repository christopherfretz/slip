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
template <class U, class V = decltype(f(mk<U>()))> constexpr int VT = sizeof(V);
int x = VT<m1::A> + VT<m1::D> + VT<n2::C>;
#ifdef PROOF
static_assert(VT<m1::A> == sizeof(R1), "A's f is m1::f");
#endif
