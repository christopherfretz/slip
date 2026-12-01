int y() { return 1; }
namespace acme { struct C { int f(); }; int C::f() { return y(); } }
namespace legacy { int y() { return 2; } }
int main() { acme::C c; return c.f(); }
