// a definition written in the enclosing namespace's opening (not its own namespace's).
namespace legacy { namespace a { int f(); } }
namespace legacy { int a::f() { return 5; } inline int g() { return a::f(); } }
int main() { return legacy::g(); }
