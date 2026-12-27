#include <t.h>
#include <utility>
namespace legacy {
using third::T;
struct S { int id = 0; };
struct Other { int id = 1; };
}
std::pair<legacy::S, third::T> get() { return {}; }
int main() { return get().first.id + legacy::Other().id - 1; }
