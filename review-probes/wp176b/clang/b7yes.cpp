namespace lam { struct S { static constexpr auto l2 = [] {}; friend int h(decltype(l2)) { return 0; } }; }
int u = h(lam::S::l2);
