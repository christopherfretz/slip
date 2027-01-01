#include <vector>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main()
{
    std::vector<legacy::proj::Item> items(1);
    return items[0].v == 1 ? 0 : 1;
}
