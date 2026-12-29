const char *volatile last;
#ifdef WRONG
using P = void;
#else
using P = int;
#endif
static const char *which(int *) {
#if __GNUC__ >= 10
#define N(x) asm(x)
#else
#define N(x)
#endif
  static const char a[] N("_ZTS1a") = "1a"; return a; }
static const char *which(void *) {
  static const char b[] N("_ZTS1b") = "1b"; return b; }
namespace legacy { int run() { P *p = nullptr;
  last = which(p); return last[1] == 'a' ? 7 : 50; } }
int main() { return legacy::run(); }
