namespace legacy { struct N { int v; N() = default; N(const N &o) : v(o.v) {} }; int g() { union { N n; int i; }; n.v = 4; return n.v; } }
int main() { return legacy::g(); }
