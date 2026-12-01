int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { struct C { int f(); }; }
namespace acme { int h(int) { return 2; } int C::f() { return h(1); } }
int main() { acme::C c; return c.f(); }
