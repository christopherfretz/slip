#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
#include "h.h"
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int k();
int main() { return look(legacy::N{3})-3 + k(); }