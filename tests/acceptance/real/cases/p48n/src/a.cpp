#include <util.h>
#include "other.h"
#include <topic.h>

namespace legacy::proj::rx {

namespace {
SET_TOPIC("UTIL");
int local() { return 0; }
}

int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one() + local(); }

}
int main() { return legacy::proj::rx::Util::read(); }
