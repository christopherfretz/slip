namespace legacy { enum class E { a = 4 }; }
namespace legacy { struct S { using enum E; int f() { return int(a); } }; }
int main() { return legacy::S().f(); }
