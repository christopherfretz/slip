namespace x { inline int f(int) { return 1; } }
namespace A2 { using namespace x; }
inline int f(long) { return 2; }
namespace legacy { using namespace A2; inline int mv() { return 0; } }
namespace legacy { inline int g() { return f(1); } }
int main() { return legacy::g() + legacy::mv(); }
