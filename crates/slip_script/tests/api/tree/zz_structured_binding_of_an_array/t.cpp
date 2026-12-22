struct X { int m[2]; };
void f(X x) {
  int arr[2] = {1, 2};
  auto [a, b] = arr;
  auto [c, d](arr);
  auto [e, g] = x.m;
  auto &[h, i] = arr;
}
