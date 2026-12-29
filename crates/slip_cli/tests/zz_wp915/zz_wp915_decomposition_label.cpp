const char *volatile last;
#ifdef WRONG
using P = void;
#else
using P = int;
#endif
struct S { char s[3]; };
static const char *which(int *) { static auto [a] asm("_ZTS1a") = S{"1a"}; return a; }
static const char *which(void *) { static auto [b] asm("_ZTS1b") = S{"1b"}; return b; }
namespace legacy { int run() { P *p = nullptr;
  last = which(p); return last[1] == 'a' ? 7 : 50; } }
int main() { return legacy::run(); }
