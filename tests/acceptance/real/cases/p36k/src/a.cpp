// p36k: file-scope using-directives spell legacy, legacy::proj (which keeps a read-only member) and the moving
// legacy::proj::req in full.
#include "kept.h"
namespace legacy::proj::req { inline int k() { return 1; } }
using namespace legacy;
using namespace legacy::proj;
using namespace legacy::proj::req;
int main() { Kept kept; return k() + kept.v == 1 ? 0 : 1; }
