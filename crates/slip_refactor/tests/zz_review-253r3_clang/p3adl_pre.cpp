inline int f(...) { return 9; }
namespace legacy { struct S {}; inline int f(S) { return 1; } }
namespace legacy { struct C { friend int f(S); }; inline int g() { return f(S{}) + ::legacy::f(S{}) * 10; } }
int main() { return legacy::g(); }
