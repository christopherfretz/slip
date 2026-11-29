namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { int x; }; }
namespace a { struct X {}; }
namespace w { template <class T> struct W { int y; }; }
namespace base_ns { int g(int outer_ns::Outer::*); }
namespace a { int h(int w::W<a::X>::*); }
int outer_ns::Outer::* pm = nullptr; int w::W<a::X>::* pw = nullptr;
int u = g(pm) + h(pw);
