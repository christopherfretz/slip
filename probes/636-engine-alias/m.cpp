namespace legacy { namespace sub { inline int h(){ return 5; } struct X { int v = 3; }; } inline int h2(){ return 2; } template<class T> struct S { int v = 7; }; struct U { int v = 4; }; }
template<> struct legacy::S<int> { int g(){ namespace q = sub; return q::h() * 10; } int k(){ return U{}.v + h2(); } sub::X x; };
int main(){ return legacy::S<int>{}.g() + legacy::S<int>{}.k() + legacy::S<int>{}.x.v + legacy::S<long>{}.v + legacy::sub::h() + legacy::h2() + legacy::U{}.v + legacy::sub::X{}.v; }
