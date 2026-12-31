namespace lib { inline int h() { return 4; } }
namespace legacy { using namespace lib; int f() { return h(); } }
int main() { return static_cast<int>(legacy::f()); }
