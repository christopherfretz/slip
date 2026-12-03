inline int f(...) { return 9; }
namespace legacy { struct S {}; inline int f(S) { return 1; } }
namespace acme { struct C { friend int legacy::f(legacy::S); }; inline int g() { return legacy::f(legacy::S{}) + ::legacy::f(legacy::S{}) * 10; } }
int main() { return acme::g(); }
