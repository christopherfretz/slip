namespace bb { struct B {}; }
namespace lam { struct S : bb::B { static constexpr auto l2 = [] {}; }; }
namespace bb { int g(decltype(lam::S::l2)); }
int u = g(lam::S::l2);
