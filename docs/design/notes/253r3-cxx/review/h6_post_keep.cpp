namespace acme { int f(); }
int acme::f() { return 1; }
int u() { return legacy::f(); }
namespace acme { inline int g() { return f(); } }
int main() { return u() + acme::g(); }
