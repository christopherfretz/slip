#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_OPS()
int Util::read() { return (kA | kB) == kB; }
}
int main() { return legacy::proj::rx::Util::read() != 0 ? 0 : 1; }
