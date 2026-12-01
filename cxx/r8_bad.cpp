namespace ext { enum E : unsigned { ex = 1, ey = 2 };
                namespace ops { constexpr E operator|(E, E) { return E(0); } } }
namespace legacy { namespace a { struct Z {}; } } namespace acme { namespace a { using ::ext::ops::operator|; } }
namespace legacy { namespace b { using namespace a; struct H { int v = int(unsigned(ext::ex | ext::ey)); }; } }
namespace acme { struct K { int v; }; }
int main() { return legacy::b::H{}.v + acme::K{}.v; }
