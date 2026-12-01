int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; }
namespace legacy { int C::f() { return h(1); } int h(int) { return 2; } }
int main() { legacy::C c; return c.f(); }
