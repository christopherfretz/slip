#define INL inline
namespace a { namespace acme {} }
namespace a::INL legacy { constexpr int g() { return 2; } }
