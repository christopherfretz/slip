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
template <class T> using R = decltype(f(mk<T>()));
template <class T, class = R1> struct PQ { static constexpr int v = 0; };
template <class T> struct PQ<T, R<T>> { static constexpr int v = 1; };
static_assert(PQ<m1::A>::v + PQ<m1::D>::v == 2, "selected");
