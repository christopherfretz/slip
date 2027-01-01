#include "tables.h"
#include <map>

namespace legacy { namespace proj { namespace db {

namespace {
std::map<int, int (*)()> registry;
struct Entry { Entry(int code, int (*f)()) { registry[code] = f; } };
}

namespace
{
    using namespace proj::tables;
    Entry entry_Blue(2, &Pick<BlueRow>::get);
}
namespace
{
    using namespace proj::tables;
    Entry entry_Green(3, &Pick<GreenRow>::get);
}

int lookup(int code) { return registry[code](); }

} } }
int main() { return legacy::proj::db::lookup(2) - 2; }
