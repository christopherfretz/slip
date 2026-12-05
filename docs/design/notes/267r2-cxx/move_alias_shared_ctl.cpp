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
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<R<T>>> { static constexpr int v = 1; };
static_assert(PP<m1::A>::v + PP<m1::D>::v + PP<n2::C>::v == 3, "selected");
template <class T, class = void> struct QQ { static constexpr int v = 0; };
template <class T> struct QQ<T, void_t<R<T> *>> { static constexpr int v = 1; };
static_assert(QQ<m1::A>::v + QQ<m1::D>::v + QQ<n2::C>::v == 3, "selected");
#ifdef PROOF
static_assert(sizeof(R<m1::A>) == sizeof(R1), "A's f is m1::f");
#endif
