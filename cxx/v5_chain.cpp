namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }
namespace legacy { namespace a { using ::ext::ops::operator|; } namespace c { using namespace a; }
  namespace b { using namespace c; struct H { int v = int(unsigned(ext::ex | ext::ey)); }; } struct K { int v; }; }
int main() { return legacy::b::H{}.v + legacy::K{}.v; }
