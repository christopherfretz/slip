constexpr int g(long) { return 4; }
namespace legacy { constexpr int g(int) { return 3; } }
using namespace legacy;
int use() { return g(1); }
