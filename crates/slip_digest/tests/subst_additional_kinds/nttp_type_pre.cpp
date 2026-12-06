struct Base0 {};
template <class T> T mk();
namespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }
namespace n2 { struct C : Base0 {}; int f(Base0); }
template <class T, decltype(f(mk<T>())) N> struct NT { static constexpr int n = sizeof(N); };
NT<n1::A, 0> a; NT<n1::D, 0> d; NT<n2::C, 0> c;
