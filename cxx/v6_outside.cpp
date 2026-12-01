namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }
constexpr ext::E operator|(ext::E, ext::E) { return ext::E(0); }
int gf(double) { return 0; }
namespace legacy { struct H { int v = int(unsigned(ext::ex | ext::ey)) + gf(1.0); }; struct K { int v; }; }
int main() { return legacy::H{}.v + legacy::K{}.v; }
