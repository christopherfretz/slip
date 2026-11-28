// U3 with M6: `namespace D = detail;` is a member of a moved block, so it moves as bytes. detail
// is mixed (X moves, Y stays), so U3 says "kept". Kept bytes in acme name acme::detail, not
// legacy::detail: D::Y (a stayer) now finds the dependency's acme::detail::Y.
namespace acme { namespace detail { constexpr int Y = 2; } }    // dependency
namespace legacy { namespace detail { constexpr int Y = 1; } }  // the stayer's view (e.g. pinned)
#ifdef POST
namespace acme { namespace detail { constexpr int X = 10; }
                 namespace D = detail;            // "kept" by U3
                 constexpr int g() { return D::X + D::Y; } }  // D::X respelled? needs none; D::Y kept
static_assert(acme::g() == EXPECT);
#else
namespace legacy { namespace detail { constexpr int X = 10; }
                   namespace D = detail;
                   constexpr int g() { return D::X + D::Y; } }
static_assert(legacy::g() == EXPECT);
#endif
int main() {}
