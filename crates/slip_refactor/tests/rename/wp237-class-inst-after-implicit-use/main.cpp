namespace n { template <class T> struct S { void f() {} }; void use(S<short>& s) { s.f(); } template struct S<short>; }
