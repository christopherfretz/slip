#include "lib.h"
#define REG(name, cls) static cls obj##name(#name); ::legacy::cfg::Base::reg(&obj##name);
namespace acme::cfg {
void regAll() { REG(A, ::legacy::cfg::CfgA); }
}
int main() { acme::cfg::regAll(); }
