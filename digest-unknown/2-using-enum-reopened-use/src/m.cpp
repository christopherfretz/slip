namespace legacy { enum class E { a = 4 }; using enum E; }
// apart
// apart
namespace legacy { int f() { return static_cast<int>(a); } }
int main() { return static_cast<int>(legacy::f()); }
