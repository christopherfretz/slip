// p34d: <string> and a class of legacy::proj that holds a std::string (gnu++23).
#include <string>
namespace legacy::proj {
struct Item { std::string s = "a"; };
}  // namespace legacy::proj
int main() { legacy::proj::Item i; return i.s == "a" ? 0 : 1; }
