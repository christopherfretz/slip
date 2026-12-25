// scale is documented here.
namespace lib {
int resize(int v);
int resize(int v);
class ruler {
  friend int resize(int v);
  static int unit() { return 3; }
};
int resize(int v) { return v * ruler::unit(); }
int thrice(int v) { return resize(v); }
}  // namespace lib
namespace other {
int scale(int v) { return v; }
}  // namespace other
struct gauge {
  int scale(int v) { return v + 1; }
};
using namespace lib;
int main() {
  int (*p)(int) = &lib::resize;
  const char* text = "scale";
  gauge g;
  int sum = p(1) + resize(2) + thrice(1) + other::scale(3) + g.scale(4);
  return sum == 20 && sizeof(resize(1)) == sizeof(int) && text[0] == 's' ? 0 : 1;
}
