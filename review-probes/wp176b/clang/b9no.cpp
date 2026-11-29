namespace a { struct X {}; } namespace w { template <class T> struct W {}; }
namespace outer_ns { struct Outer : w::W<a::X> {}; }
namespace a { int g(outer_ns::Outer); }
int u = g(outer_ns::Outer{});
