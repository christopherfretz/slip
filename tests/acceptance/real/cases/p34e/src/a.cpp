// p34e: two pointers to a class of legacy::proj compared with std::compare_three_way (gnu++23).
#include <compare>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main() { legacy::proj::Item a[2]; return std::compare_three_way{}(&a[0], &a[1]) < 0 ? 0 : 1; }
