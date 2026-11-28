namespace acme {
struct From {
  int v;
  constexpr operator int() const { return v; }
};
struct To {
  int v;
  constexpr To(From f) : v(f.v + 1) {}
};
}
constexpr int take_int(int x) { return x; }
constexpr int take_to(acme::To t) { return t.v; }
static_assert(take_int(acme::From{7}) == 7);
static_assert(take_to(acme::From{7}) == 8);
