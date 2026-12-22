namespace lib {
struct box {
  int w, h;
  int area() const { return w * h; }
  int area(int extra) { return this->area() + extra; }
};
struct crate : box {
  int twice() const { return area() + box::area(); }
};
struct tile {
  int area() const { return 1; }
};
}  // namespace lib
int main() {
  lib::crate c{{2, 3}};
  int (lib::box::*p)() const = &lib::box::area;
  // The area() of a tile is its own.
  return (c.*p)() + c.twice() + c.area(1) + c.lib::box::area() + lib::tile{}.area() == 32 ? 0 : 1;
}
