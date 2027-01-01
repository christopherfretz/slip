// p34g: <system_error> and a class of legacy::proj (gnu++23).
#include <system_error>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main() { legacy::proj::Item i; return i.v == 1 ? 0 : 1; }
