namespace lib {
struct box {
  int w, h;
  int surface() const { return w * h; }
  int surface(int extra) { return this->surface() + extra; }
};
struct crate : box {
  int twice() const { return surface() + box::surface(); }
};
struct tile {
  int area() const { return 1; }
};
}  // namespace lib
int main() {
  lib::crate c{{2, 3}};
  int (lib::box::*p)() const = &lib::box::surface;
  // The area() of a tile is its own.
  return (c.*p)() + c.twice() + c.surface(1) + c.lib::box::surface() + lib::tile{}.area() == 32 ? 0 : 1;
}
