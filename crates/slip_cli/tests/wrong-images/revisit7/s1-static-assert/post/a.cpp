namespace acme { namespace detail { namespace v2 { constexpr int k = 1; } } using namespace detail; }
namespace acme::v2 { constexpr int k = 2; }
static_assert(acme::v2::k >= 1);
