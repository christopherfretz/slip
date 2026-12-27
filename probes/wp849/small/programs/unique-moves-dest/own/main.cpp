#include <memory>
#include <t.h>
namespace legacy {
struct D : acme::Base {};
struct Other { int id = 1; };
}
std::unique_ptr<acme::Base> make() { return std::unique_ptr<legacy::D>(new legacy::D); }
int main() { return make() ? legacy::Other().id - 1 : 1; }
