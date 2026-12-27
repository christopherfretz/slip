#include "dep/dep.h"
namespace legacy {
struct Info {
int v;
};
}
static_assert(sizeof(touch(legacy::Info{})) == 4, "");
int main() { return seen<int>(0); }
