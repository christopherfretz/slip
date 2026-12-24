#include <tuple>
namespace legacy { auto [x, y] = std::tuple<int, int>(3, 4); }
int main() { return legacy::x + legacy::y; }
