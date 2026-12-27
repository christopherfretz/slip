int f();
template <class T> int g() {
  static int s = f();
  return s;
}
int u() { return g<int>(); }
