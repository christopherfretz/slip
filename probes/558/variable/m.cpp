namespace ext { constexpr int a = 4; }
namespace legacy { using ext::a; }
int f() { using namespace legacy; return a; }
int main() { return f(); }
