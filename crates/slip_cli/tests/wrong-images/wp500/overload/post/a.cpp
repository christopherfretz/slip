namespace acme { int pick(int) { return 2; } }
using namespace ::acme; namespace legacy { } using namespace ::legacy;
namespace legacy { int pick(long) { return 1; } }
int read() { return pick(1); }
