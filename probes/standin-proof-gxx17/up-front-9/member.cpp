template<int> struct A { void f() {} };
extern template struct A<0>;
void g(A<0>& a) { a.f(); }
