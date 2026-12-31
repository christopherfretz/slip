namespace legacy { struct N { int v; N(int v) : v(v) {} N(const N &o) : v(o.v) {} ~N() {} }; struct S { union { N n; char c; }; S() : n(4) {} ~S() { n.~N(); } int g() { return n.v; } }; }
int main() { return legacy::S().g(); }
