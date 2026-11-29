namespace acme {
struct Base {
  constexpr int f(int x) const { return x; }
};
}
struct Derived : acme::Base {
  using legacy::Base::f;
  constexpr int f(double) const { return 99; }
};
static_assert(Derived{}.f(7) == 7);
