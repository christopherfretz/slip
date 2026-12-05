namespace x { inline int f(int) { return 1; } }
inline int f(long) { return 2; }
namespace legacy { using namespace x; inline int mv() { return 0; } }
namespace legacy { inline int g() { return f(1); } }
int main() { return legacy::g() + legacy::mv(); }
