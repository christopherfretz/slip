namespace outer {
  int y() { return 0; }
  int h() { return 10; }
  namespace inner {
    int h() { return 20; }
    struct C { int f(); };
  }
  int inner::C::f() { return 1; }
}
