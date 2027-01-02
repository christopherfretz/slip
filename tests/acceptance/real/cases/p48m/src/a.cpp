#include <util.h>
#include "other.h"
#include <topic.h>

namespace legacy::proj::rx {

SET_TOPIC("UTIL");

int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }

}
int main() { return legacy::proj::rx::Util::read(); }
