#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_UNIT()
int Util::read() { return 1_u - legacy::proj::other::one(); }
}
int main() { return legacy::proj::rx::Util::read(); }
