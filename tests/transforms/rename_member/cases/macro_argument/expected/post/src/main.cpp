#define REQUIRE(condition) \
  if (!(condition)) return 1
namespace lib {
struct box {
  int w, h;
  int surface() const { return w * h; }
};
}  // namespace lib
int main() {
  lib::box b{2, 3};
  REQUIRE(b.surface() == 6);
  REQUIRE((&b)->surface() > 5);
  return 0;
}
