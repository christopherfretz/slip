#define ERR(m) [[gnu::error(m)]]
namespace acme { ERR("boom") int a(); }
int u() { return acme::a(); }
