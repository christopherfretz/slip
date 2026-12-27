namespace legacy { int k() { return 3; } }
namespace other { namespace acme { int k(); } }
using namespace other;
int n() { return legacy::k(); }
