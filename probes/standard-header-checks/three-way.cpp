#include <compare>
inline bool less(void *a, void *b) { return std::compare_three_way()(a, b) < 0; }
namespace legacy {
struct S {};
}
int main() { return 0; }
