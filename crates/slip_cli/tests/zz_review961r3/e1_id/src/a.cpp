#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_TOPIC("UTIL")
int Util::read() { return ID(topic_slot(0))[0]; }
}
int main() { return legacy::proj::rx::Util::read() != 0 ? 0 : 1; }
