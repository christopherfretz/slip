#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_HELP()
int Util::read() { return HELP(Tag{}); }
int peek() { return HELP(Tag{}); }
}
int main() { return legacy::proj::rx::Util::read() + legacy::proj::rx::peek(); }
