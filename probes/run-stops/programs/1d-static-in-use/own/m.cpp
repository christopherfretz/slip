#include <tuple>
namespace legacy { static auto [x, y] = std::make_pair(3, 4); int f() { return x + y; } }
int main() { return legacy::f(); }
