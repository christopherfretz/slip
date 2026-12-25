#include "new_dep.h"
namespace acme { struct Q {}; }
struct Other {};
struct Obj : acme::Q, Other { struct acme { using Q = Other; }; };
template <class T> void f(T *p) { p->acme::Q::~Q(); }
void use(Obj *o) { f(o); }
