#include "side.h"
struct X { int w=0; X(){} X(int){w=1;} };
struct Y { int w=0; Y(){} Y(int){w=2;} };
typedef X Z;
#ifdef B
template<class T> struct S : X, Y { S() : Y(1) {} typedef Y Z; };
#else
template<class T> struct S : X, Y { S() : Z(1) {} typedef Y Z; };
#endif
S<int> s;
