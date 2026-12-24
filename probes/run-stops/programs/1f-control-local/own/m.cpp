#include <tuple>
namespace legacy { int f() { auto [x, y] = std::tuple<int, int>(3, 4); return x + y; } }
int main() { return legacy::f(); }
