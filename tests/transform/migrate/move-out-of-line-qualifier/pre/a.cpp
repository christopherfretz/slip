namespace legacy {
struct C {
  static constexpr int f();
  struct Inner;
};
}
constexpr int legacy::C::f() { return 7; }
struct legacy::C::Inner {
  static constexpr int v = 8;
};
static_assert(legacy::C::f() == 7);
static_assert(legacy::C::Inner::v == 8);
