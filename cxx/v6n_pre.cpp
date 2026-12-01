namespace ext { enum E : unsigned { ex = 1, ey = 2 }; }
namespace outer { constexpr ext::E operator|(ext::E, ext::E) { return ext::E(0); }
  namespace legacy { struct H { int v = int(unsigned(ext::ex | ext::ey)); }; struct K { int v; }; } }
int main() { return outer::legacy::H{}.v + outer::legacy::K{}.v; }
