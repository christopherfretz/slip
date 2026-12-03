namespace legacy { int x = 1; }
namespace acme { int x = 2; }
int f() { return legacy::x + acme::x; }
