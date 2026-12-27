namespace a { struct S; void fr(int); struct T { int g(); }; }
struct S0;
struct X { friend struct a::S; friend struct S0; friend void a::fr(int); friend int a::T::g(); friend a::T; };
template<class T> struct P { friend T; friend struct Q0; };
template<class T> struct V { int i; };
template<> struct V<int> { int j; };
template<class T> struct V<T*> { int k; };
template struct V<char>;
template<class T> T w(T t) { return t; }
template<> int w<int>(int t) { return t; }
template long w(long);
namespace n { template<class T> struct W { T t; }; template<class T> void z(T); }
template struct n::W<int>;
template<> void n::z<int>(int) {}
