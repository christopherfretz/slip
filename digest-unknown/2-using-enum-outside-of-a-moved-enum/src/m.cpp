namespace legacy { enum class E { a = 4 }; }
namespace app { using enum legacy::E; int f() { return int(a); } }
int main() { return app::f(); }
