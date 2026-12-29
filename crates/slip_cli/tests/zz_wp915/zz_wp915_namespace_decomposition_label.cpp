const char *volatile last;
#ifdef WRONG
using P = void;
#else
using P = int;
#endif
static const char x[3] = "1a", y[3] = "1b";
static auto [a0, a1, a2] asm("_ZTS1a") = x;
static auto [b0, b1, b2] asm("_ZTS1b") = y;
static const char *which(int *) { return &a0; }
static const char *which(void *) { return &b0; }
namespace legacy { int run() { P *p = nullptr;
  last = which(p); return last[1] == 'a' ? 7 : 50; } }
int main() { return legacy::run(); }
