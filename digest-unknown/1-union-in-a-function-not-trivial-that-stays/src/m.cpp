struct N { int v; N() = default; N(const N &o) : v(o.v) {} }; int f() { union { N n; int i; }; n.v = 4; return n.v; }
namespace legacy { int g() { return 0; } }
int main() { return f(); }
