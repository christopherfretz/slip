// with the side of f's declaration in its namespace (M): `legacy::f` reroot, `f` keep.
namespace acme { int f(); }
int acme::f() { return 1; }
int u() { return acme::f(); }
namespace acme { inline int g() { return f(); } }
int main() { return u() + acme::g(); }
