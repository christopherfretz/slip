#include "d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
inline VB* vl(){ static Vt<long> v; return &v; }
inline VB* vi(){ static Vt<int> v; return &v; }
int main(){ return vi()->f()*4+vl()->f(); }
