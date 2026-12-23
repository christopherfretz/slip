#include "d.h"
namespace legacy{ struct E:B{}; }
int x=sizeof(hit(legacy::E{},0));
int z=sizeof(af<long>())+sizeof(af<int>());
constexpr int f(int){ return 5; }
int f(long){ return X<int>::m; }
int main(){ return X<long>::m*10+X<int>::m; }
