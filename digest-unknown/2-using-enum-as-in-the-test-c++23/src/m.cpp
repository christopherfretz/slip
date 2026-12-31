namespace legacy { enum class E { a = 4 }; }
namespace legacy { using enum E; int f() { return int(a); } }
int main() { return static_cast<int>(legacy::f()); }
