#include "d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
inline int y(){ return rd<long>(); }
int z=Vt<int>().g();
int main(){ return rd<int>()*4+rd<long>(); }
