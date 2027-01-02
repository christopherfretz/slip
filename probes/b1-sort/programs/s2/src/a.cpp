#include <decimal/decimal>
#include <boost/sort/sort.hpp>
namespace legacy {
inline int one() { return 1; }
inline std::decimal::decimal64 two() { return std::decimal::decimal64(2); }
}
int main() { return legacy::one() - 1; }
