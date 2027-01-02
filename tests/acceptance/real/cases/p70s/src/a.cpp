#include <holder.h>
namespace legacy::proj {
struct Thing { int v = 1; };
inline int use(const lib::Holder<Thing>& h) { return h->v; }
}
int main() { legacy::proj::Thing t; lib::Holder<legacy::proj::Thing> h{&t}; return legacy::proj::use(h) - 1; }
