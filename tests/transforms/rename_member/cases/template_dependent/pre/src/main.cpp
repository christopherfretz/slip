namespace lib {
struct box {
  int w, h;
  int area() const { return w * h; }
};
}  // namespace lib
template <class T>
struct sum {
  T first;
  int total() const { return first.area(); }
};
int main() { return sum<lib::box>{{2, 3}}.total() == 6 ? 0 : 1; }
