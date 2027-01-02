// No unit calls it.
namespace acme { inline int k() { return 8; } inline int (*kq())() { return &k; } }
int h() { return acme::kq()(); }
