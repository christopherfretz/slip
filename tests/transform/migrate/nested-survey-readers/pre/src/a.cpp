#include "src/api.h"
namespace outer {
#define LEG_F() legacy::f()
#define LEG_CALL(fn) legacy::fn()
#define OUT_KEEP() outer::keep()
#define OUT_CALL(fn) outer::fn()
inline int use_macros() { return LEG_F() + LEG_CALL(f) + OUT_KEEP() + OUT_CALL(keep); }
#if 0
inline int dead_leg() { return legacy::f(); }
#endif
#if 0
inline int dead_out() { return outer::keep(); }
#endif
inline const char *names() {
  const char *a = "legacy::Widget";
  const char *b = "outer::keep";
  const char *c = "outer::legacy::Widget";
  return a[0] ? b : c;
}
}
int main() { return outer::use_macros() + outer::legacy::rel_val() + outer::legacy::rooted_val() + outer::names()[0]; }
#define LEG_UNUSED() legacy::y()
