namespace legacy { enum class E { a = 4 }; }
namespace legacy { using E::a; int f() { return int(a); } }
int main() { return static_cast<int>(legacy::f()); }
