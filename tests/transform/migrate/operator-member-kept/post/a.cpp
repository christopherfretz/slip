namespace acme {
struct Num {
  int v;
  constexpr Num operator+(Num o) const { return {v + o.v}; }
};
}
static_assert((acme::Num{2} + acme::Num{3}).v == 5);
