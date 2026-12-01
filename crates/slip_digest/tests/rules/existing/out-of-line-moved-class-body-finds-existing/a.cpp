namespace acme { int h(long) { return 1; } }
namespace legacy { int h(int) { return 2; } struct C { int f(); }; int C::f() { return h(1L); } }
int main() { legacy::C c; return c.f(); }
