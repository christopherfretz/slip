int g(long) { return 2; }
namespace legacy { int s() { return 0; } }
namespace acme { int g(int) { return 1; } }
using namespace legacy;
int z() { return acme::g(1) + s(); }
