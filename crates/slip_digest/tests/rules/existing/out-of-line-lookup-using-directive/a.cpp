int h(int) { return 1; }
namespace other { int h(long) { return 2; } }
namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; }
namespace legacy { using namespace other; int C::f() { return h(1L); } }
int main() { legacy::C c; return c.f(); }
