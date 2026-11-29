namespace a { struct X {}; }
namespace w { template <class T> struct W {}; }
namespace d { struct D : w::W<a::X> {}; }
namespace a { int operator-(d::D, w::W<a::X>) { return 2; } }
d::D dv; w::W<a::X> wv;
int use_it() { return dv - wv; }
