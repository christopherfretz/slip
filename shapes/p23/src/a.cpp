#include "lib.h"
namespace legacy::proj {
struct Ctx { METHOD(bool, blocked, (const vend::Handle&)) };   // vend::Handle is read-only and gets requalified
}
int main() { legacy::vend::Handle h; return legacy::proj::Ctx().blocked(h) ? 1 : 0; }
