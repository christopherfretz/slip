#include <sw.h>
namespace legacy::proj::tab {

SWITCH(enable_fix);

namespace {
using namespace vend;
const Tag kCases[] = { Tag{}, Tag{} };
int count() { return enable_fix.on() ? kCases[0].v : 0; }
}

int run() { return count(); }

}
int main() { return legacy::proj::tab::run() - 3; }
