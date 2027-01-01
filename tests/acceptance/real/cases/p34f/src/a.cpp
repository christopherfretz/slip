// p34f: two iterators of a std::vector of a class of legacy::proj compared with < (gnu++23).
#include <vector>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main() { std::vector<legacy::proj::Item> items(2); return items.begin() < items.end() ? 0 : 1; }
