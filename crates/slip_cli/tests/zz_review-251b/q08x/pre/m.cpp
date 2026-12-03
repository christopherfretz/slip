int *p = new int;
static __builtin_va_list *vp;
namespace legacy { int f(); }
int u() { return legacy::f(); }
