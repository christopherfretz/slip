namespace ext { enum E : unsigned { ex = 1, ey = 2 };
                namespace ops { constexpr E operator|(E, E) { return E(0); } } }
namespace legacy { namespace a { struct Z {}; using ::ext::ops::operator|; }
                   namespace b { using namespace a; template <class T> struct H { int v = int(unsigned(T(1) | T(2))); }; }
                   struct K { int v; }; }
int main() { return legacy::b::H<ext::E>{}.v + legacy::K{}.v; }
