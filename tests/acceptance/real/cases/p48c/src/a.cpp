#include "util.h"
#include "topic.h"

namespace legacy::proj::rx {

SET_TOPIC("UTIL");

int Util::read() { return TOPIC()[0] == 'U' ? 0 : 1; }

}
int main() { return legacy::proj::rx::Util::read(); }
