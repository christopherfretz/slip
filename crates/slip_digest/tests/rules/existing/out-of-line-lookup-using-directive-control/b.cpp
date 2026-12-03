int h(int) { return 1; }
namespace other { int h(long) { return 2; } }
namespace acme { int x() { return 0; } }
namespace acme { using namespace other; struct C { int f(); }; }
namespace acme { int C::f() { return h(1L); } }
int main() { acme::C c; return c.f(); }
