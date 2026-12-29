#include "lib.h"
#define REG(name) static Cfg##name obj##name(#name); Base::reg(&obj##name);
namespace legacy::cfg {
void regAll() { REG(A); }
}
int main() { legacy::cfg::regAll(); }
