constexpr int g(long) { return 4; }
namespace acme { constexpr int g(int) { return 3; } }
using namespace acme;
int use() { return g(1); }
