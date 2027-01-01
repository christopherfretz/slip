#include "tables.h"
#include <map>

namespace legacy { namespace proj { namespace db {

namespace {
std::map<int, int (*)()> registry;
struct Entry { Entry(int code, int (*f)()) { registry[code] = f; } };
}

#define MAP_ROW(T, CODE)                         \
namespace                                        \
{                                                \
    using namespace proj::tables;                \
    Entry entry_##T(CODE, &Pick<T##Row>::get);   \
}

#include "mapping.h"

#undef MAP_ROW

int lookup(int code) { return registry[code]() * legacy::proj::other::one(); }

} } }
int main() { return legacy::proj::db::lookup(2) - 2; }
