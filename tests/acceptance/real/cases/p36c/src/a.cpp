// p36c: a using-directive at namespace scope spells a moving namespace with its full old name, while
// legacy::proj itself keeps a read-only member.
#include "kept.h"
namespace legacy::proj::store::impl { inline int k() { return 1; } }
namespace legacy::proj::store {
using namespace legacy::proj::store::impl;
inline int u() { return k(); }
}  // namespace legacy::proj::store
int main() { legacy::proj::Kept kept; return legacy::proj::store::u() + kept.v == 1 ? 0 : 1; }
