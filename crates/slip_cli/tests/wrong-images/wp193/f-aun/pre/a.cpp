namespace legacy { constexpr int g() { return 2; } }
namespace other { static union { int acme; }; }
using namespace other;
inline int u() { return acme; }
