namespace legacy {
struct Item {
  int v;
};
constexpr void swap(Item &a, Item &b) {
  int t = a.v;
  a.v = b.v;
  b.v = t;
}
}
constexpr int check() {
  legacy::Item a{1}, b{2};
  swap(a, b);
  return a.v * 10 + b.v;
}
static_assert(check() == 21);
