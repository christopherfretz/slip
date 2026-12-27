#include <memory>
#include <t.h>
namespace legacy {
struct D : third::Base {};
struct Other { int id = 1; };
}
std::unique_ptr<third::Base> make() { return std::unique_ptr<legacy::D>(new legacy::D); }
int main() { return make() ? legacy::Other().id - 1 : 1; }
