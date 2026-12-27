#include "dep/d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(hit(legacy::E{},0));
struct S{ F f=1; };
int main(){ return g1<long>(); }
