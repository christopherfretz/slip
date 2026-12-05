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
template <class T> requires requires { f(mk<T>()); } constexpr int h() { return 1; }
int x = h<n1::A>() + h<n1::D>() + h<n2::C>();
#ifdef PROOF
static_assert(sizeof(f(mk<n1::A>())) == sizeof(R1), "A's f is n1::f");
#endif
