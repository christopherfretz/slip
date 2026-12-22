void f(int i) {
  [[likely]] i++;
  [[unknown::q]] i++;
}
