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
namespace n1 { struct A : Base0 {}; R1 f(Base0); }
namespace n2 { struct B : Base0 {}; R2 f(Base0); }
template <class T> using R = decltype(f(mk<T>()));
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<R<T>>> { static constexpr int v = 1;
#ifdef PROOF
  static_assert(sizeof(R<T>) == (__is_same(T, n1::A) ? sizeof(R1) : sizeof(R2)), "A's f is n1::f, B's is n2::f");
#endif
};
static_assert(PP<n1::A>::v + PP<n2::B>::v == 2, "selected");
