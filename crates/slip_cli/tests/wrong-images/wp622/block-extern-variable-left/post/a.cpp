namespace acme { extern "C" int v; int v = 3; inline bool same(const int *q) { return q == &v; } }
namespace legacy { extern "C" { int m() { extern int v; return acme::same(&v) ? 1 : 2; } } }
int main() { return legacy::m(); }
