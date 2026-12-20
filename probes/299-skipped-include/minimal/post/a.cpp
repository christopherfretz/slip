#include "dep.h"
namespace outer {
}
namespace acme {
int use() { return dep(); }
}
int main() { return acme::use(); }
