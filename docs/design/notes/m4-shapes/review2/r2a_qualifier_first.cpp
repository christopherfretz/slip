// R2(a): every component of `Y::X` names a class whose post-image name is its name now, so
// it is kept, with no R5 check. The first component is looked up unqualified, and from acme it
// finds the dependency's acme::Y.
struct Y { static constexpr int X = 1; };                        // global, stays
namespace acme { struct Y { static constexpr int X = 2; }; }     // dependency
#ifdef POST
namespace acme { constexpr int g() { return Y::X; } static_assert(g() == X_EXPECT); }
#else
namespace legacy { constexpr int g() { return Y::X; } static_assert(g() == X_EXPECT); }
#endif
