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
namespace m1 { struct A : Base0 {}; struct D : Base0 {}; R1 f(Base0); R1 operator+(Base0, int); R1 operator,(Base0, int); R1 operator-(Base0); R1 operator~(Base0); }
namespace n2 { struct C : Base0 {}; R2 f(Base0); R2 operator+(Base0, int); R2 operator,(Base0, int); R2 operator-(Base0); R2 operator~(Base0); }
template <class U, class V = decltype(mk<U>() + 0)> struct DD { using type = void; using v = V; };
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, typename DD<T>::type> { static constexpr int v = 1; };
static_assert(PP<m1::A>::v + PP<m1::D>::v + PP<n2::C>::v == 3, "selected");
#ifdef PROOF
static_assert(sizeof(DD<m1::A>::v) == sizeof(R1), "A's binding is m1's");
#endif
