namespace legacy { enum class E { a = 4 }; }
// apart
// apart
namespace legacy { using enum E; int f() { return 0; } }
int main() { return static_cast<int>(legacy::a) + legacy::f(); }
