#include "bm.h"
namespace legacy {
struct SpecialCaseList { static unsigned mode() { return unsigned(sys::fs::perms::r | sys::fs::perms::w); } };
}
int main() { return legacy::SpecialCaseList::mode() == 3 ? 0 : 1; }
