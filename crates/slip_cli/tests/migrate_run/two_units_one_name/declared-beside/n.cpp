namespace legacy { int k(); }
namespace acme { inline int k() { return 9; } inline int (*kq())() { return &k; } }
int g() { return acme::kq()(); }
