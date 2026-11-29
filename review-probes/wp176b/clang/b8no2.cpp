namespace a { struct X {}; } namespace bt { struct BT {}; }
namespace w { template <class T> struct W : bt::BT { struct N {}; }; }
namespace bt { int g(w::W<a::X>::N); }
int u = g(w::W<a::X>::N{});
