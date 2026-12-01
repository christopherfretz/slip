#define INL inline
namespace a { namespace acme {} }
namespace a::INL acme { constexpr int g() { return 2; } }
