constexpr int h(long) { return 2; }
constexpr int g(long) { return 4; }
namespace legacy { constexpr int h(int) { return 1; } }
namespace acme { constexpr int g(int) { return 3; } }
using namespace legacy; using namespace ::acme;
int use() { return h(1) + g(1); }
