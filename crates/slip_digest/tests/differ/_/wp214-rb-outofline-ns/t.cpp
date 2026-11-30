#include "side.h"
// out-of-line definition at global scope: Z is found in the class's namespace N before the global Z
struct X { int w=0; X(){} X(int){w=1;} };
struct Y { int w=0; Y(){} Y(int){w=2;} };
namespace N { typedef X Z; template<class T> struct S : X, Y { S(); }; }
typedef Y Z;
#ifdef B
template<class T> N::S<T>::S() : Y(1) {}
#else
template<class T> N::S<T>::S() : Z(1) {}
#endif
N::S<int> s;
