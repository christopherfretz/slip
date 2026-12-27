template<class T> concept C = sizeof(T) > 0;
template<class T> inline T f1(T a) { return a; }
template<class T> T f2(T a);
template<class T> [[nodiscard]] static constexpr const T *f3(T a) noexcept;
template<class T> auto f4(T) -> int;
template<class T> requires C<T> int f5(T);
template<class T> requires (sizeof(T) > 1) && C<T> int f6(T) requires C<T> { return 1; }
template<C T> void f7(T) {}
template<class T> struct S1 { T a; };
template<class T> class S2;
template<class T> requires C<T> struct [[deprecated]] alignas(8) S3 final : S1<T> {};
template<class T> union U1 { T t; };
template<class T, int N> struct M {
  M(); explicit M(int); ~M(); operator T() const; M &operator=(const M &);
  template<class U> M(U *); template<class U> explicit M(U &); template<class U> operator U(); template<class U> explicit operator U *();
  template<class U> void m1(U); template<class U> static U m2(U) { return U(); } template<class U> struct In; template<class U> class In2 { U u; };
  template<class U> friend void fr1(U); template<class U> friend void fr2(U) {} template<class U> friend struct Fr3; template<class U> friend class S2;
  template<class U> requires C<U> void m3(U); template<class U> U operator+(U);
  void o1(int); static int o2; struct NN; enum class E : int;
};
template<class T, int N> M<T, N>::M() {}
template<class T, int N> M<T, N>::~M() {}
template<class T, int N> M<T, N>::operator T() const { return T(); }
template<class T, int N> void M<T, N>::o1(int) {}
template<class T, int N> int M<T, N>::o2 = 3;
template<class T, int N> struct M<T, N>::NN { int k; };
template<class T, int N> enum class M<T, N>::E : int { a };
template<class T, int N> template<class U> void M<T, N>::m1(U) {}
template<class T, int N> template<class U> M<T, N>::M(U *) {}
template<class T, int N> template<class U> struct M<T, N>::In { U u; };
template<class T, int N> template<class U> requires C<U> void M<T, N>::m3(U) {}
template<> struct S1<int> { int z; };
template<class T> struct S1<T *> { T *z; };
template<class T> requires C<T> struct S1<T &> {};
template<> inline int f1<int>(int a) { return a; }
template<> template<> void M<int, 1>::m1<int>(int) {}
template<> void M<int, 2>::o1(int) {}
template<> int M<int, 3>::o2 = 4;
template<class T> S1(T) -> S1<T>;
template<class T> int sv = 1; template<class T> int sv<T *> = 2; template<> int sv<int> = 3;
template<class T> using Al = S1<T>;
template int f1<char>(char); template struct S1<char>; extern template struct S1<short>;
template<class T> extern int f9(T); extern "C++" template<class T> void f10(T) {} 
auto f11(auto x) { return x; }
template<class T> struct S4 { } ;
template<template<class> class TT> void f12() { }
template<class T> int (*f13(T))[3];
template<class T> __attribute__((noinline)) void f14(T);
template<class T> struct __attribute__((packed)) S5 {};
template<class T> const struct S1<T> f15();
