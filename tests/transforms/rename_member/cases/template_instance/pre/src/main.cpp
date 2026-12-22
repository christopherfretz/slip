namespace lib {
struct box {
  int w, h;
  int area() const { return w * h; }
};
}  // namespace lib
template <class T>
struct sum {
  T first;
  int total() const { return static_cast<int>(first) + lib::box{1, 1}.area(); }
};
int main() { return sum<int>{2}.total() + sum<long>{3}.total() == 7 ? 0 : 1; }
