namespace legacy {
struct Range {
  int data[2];
  constexpr const int *begin() const { return data; }
  constexpr const int *end() const { return data + 2; }
};
}
constexpr int sum() {
  legacy::Range r{{1, 2}};
  int s = 0;
  for (int x : r) {
    s += x;
  }
  return s;
}
static_assert(sum() == 3);
