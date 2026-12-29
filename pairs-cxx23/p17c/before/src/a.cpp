#include "lib.h"
#define REG(name, cls) static cls obj##name(#name); Base::reg(&obj##name);
namespace legacy::cfg {
void regAll() { REG(A, CfgA); }
}
int main() { legacy::cfg::regAll(); }
