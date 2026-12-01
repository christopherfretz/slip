int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { struct C { static int v; }; }
namespace legacy { int C::v = h(1); int h(int) { return 2; } }
int main() { return legacy::C::v; }
