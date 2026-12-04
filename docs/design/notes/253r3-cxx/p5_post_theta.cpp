namespace legacy { inline int f() { return 1; } }
namespace acme { inline int g() { int f(); return legacy::f(); } }
int main() { return acme::g(); }
