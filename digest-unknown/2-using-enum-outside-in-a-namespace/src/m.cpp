namespace lib { enum class E { a = 4 }; using enum E; int f() { return int(a); } }
namespace legacy { int g() { return 0; } }
int main() { return lib::f(); }
