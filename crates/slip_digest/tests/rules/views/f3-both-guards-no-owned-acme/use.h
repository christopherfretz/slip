#ifdef B
namespace legacy {}
namespace acme {}
using namespace acme;
using namespace legacy;
#else
using namespace legacy;
#endif
