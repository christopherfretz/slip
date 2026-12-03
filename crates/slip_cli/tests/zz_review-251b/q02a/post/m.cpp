int *p = new int;
namespace acme { int mine(); }
using namespace acme;
int u() { return mine(); }
