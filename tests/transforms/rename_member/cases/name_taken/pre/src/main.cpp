namespace lib {
struct box {
  int w, h;
  int area() const { return w * h; }
  int surface(int sides) const { return sides * area(); }
};
}  // namespace lib
int main() { return lib::box{2, 3}.surface(2) == 12 ? 0 : 1; }
