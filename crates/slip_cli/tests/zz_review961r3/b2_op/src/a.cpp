#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_T()
int Util::read() { return ADD(Tag{}); }
}
int main() { return legacy::proj::rx::Util::read() != 0 ? 0 : 1; }
