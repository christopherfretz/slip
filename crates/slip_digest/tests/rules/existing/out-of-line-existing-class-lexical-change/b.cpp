namespace outer {
  int h() { return 10; }
  namespace inner {
    int y() { return 0; }
    int h() { return 20; }
    struct C { int f(); };
    int C::f() { return 1; }
  }
}
