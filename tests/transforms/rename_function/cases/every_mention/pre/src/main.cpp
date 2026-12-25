// scale is documented here.
namespace lib {
int scale(int v);
int scale(int v);
class ruler {
  friend int scale(int v);
  static int unit() { return 3; }
};
int scale(int v) { return v * ruler::unit(); }
int thrice(int v) { return scale(v); }
}  // namespace lib
namespace other {
int scale(int v) { return v; }
}  // namespace other
struct gauge {
  int scale(int v) { return v + 1; }
};
using namespace lib;
int main() {
  int (*p)(int) = &lib::scale;
  const char* text = "scale";
  gauge g;
  int sum = p(1) + scale(2) + thrice(1) + other::scale(3) + g.scale(4);
  return sum == 20 && sizeof(scale(1)) == sizeof(int) && text[0] == 's' ? 0 : 1;
}
