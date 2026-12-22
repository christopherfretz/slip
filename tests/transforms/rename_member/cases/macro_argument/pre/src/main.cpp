#define REQUIRE(condition) \
  if (!(condition)) return 1
namespace lib {
struct box {
  int w, h;
  int area() const { return w * h; }
};
}  // namespace lib
int main() {
  lib::box b{2, 3};
  REQUIRE(b.area() == 6);
  REQUIRE((&b)->area() > 5);
  return 0;
}
