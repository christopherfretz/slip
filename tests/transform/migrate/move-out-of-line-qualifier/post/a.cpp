namespace acme {
struct C {
  static constexpr int f();
  struct Inner;
};
}
constexpr int acme::C::f() { return 7; }
struct acme::C::Inner {
  static constexpr int v = 8;
};
static_assert(acme::C::f() == 7);
static_assert(acme::C::Inner::v == 8);
