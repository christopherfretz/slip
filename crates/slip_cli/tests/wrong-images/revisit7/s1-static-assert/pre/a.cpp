namespace acme { namespace detail { namespace v2 { constexpr int k = 1; } } using namespace detail; }
namespace legacy { constexpr int k = 2; }
static_assert(acme::v2::k >= 1);
