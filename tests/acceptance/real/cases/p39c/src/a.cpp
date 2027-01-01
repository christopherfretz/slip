// p39c: a class of legacy::proj and <iostream>.
#include <iostream>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main() { legacy::proj::Item i; std::cout << i.v << '\n'; return 0; }
