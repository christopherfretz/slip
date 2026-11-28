#include "old_dep.h"
#include "new_dep.h"
namespace legacy {
    using namespace acme;
}
namespace acme {
    int g();
    using namespace acme;
    using namespace legacy;
}
