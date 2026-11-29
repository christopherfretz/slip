namespace legacy {
struct Num {
  int v;
  constexpr Num operator+(Num o) const { return {v + o.v}; }
};
}
static_assert((legacy::Num{2} + legacy::Num{3}).v == 5);
