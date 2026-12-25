#include "new_dep.h"
namespace legacy { struct Q {}; }
struct Other {};
struct Obj : legacy::Q, Other { struct acme { using Q = Other; }; };
template <class T> void f(T *p) { p->legacy::Q::~Q(); }
void use(Obj *o) { f(o); }
