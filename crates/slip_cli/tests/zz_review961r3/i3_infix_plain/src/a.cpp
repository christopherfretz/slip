#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_OPS()
int Util::read() { return Tag{} + 1; }
}
int main() { return legacy::proj::rx::Util::read() != 0 ? 0 : 1; }
