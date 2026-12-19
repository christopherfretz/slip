void check(bool, const char *);
#define CHECK(e) check((e), #e)
const int k = 2;
namespace m { int renamed(long x) { return int(x); } }
using namespace m;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
int u() { return renamed(1L); }
