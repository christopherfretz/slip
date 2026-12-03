int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { struct C { static int v; }; }
namespace acme { int h(int) { return 2; } int C::v = h(1); }
int main() { return acme::C::v; }
