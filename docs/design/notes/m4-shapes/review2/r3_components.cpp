// R3: `legacy::X` written in owned code outside the old root becomes `acme::X` "with as many
// components as W had where that still denotes it". Deciding "still denotes" is a lookup of
// the first component at the context: here `acme` finds other::acme.
#ifdef POST
namespace acme { constexpr int X = 1; }
#else
namespace legacy { constexpr int X = 1; }
#endif
namespace other {
  namespace acme { constexpr int X = 2; }        // owned or not, it is in scope at the use
#ifdef POST
  static_assert(acme::X == 1);                   // R3 with one component: now other::acme::X
#else
  static_assert(legacy::X == 1);
#endif
}
