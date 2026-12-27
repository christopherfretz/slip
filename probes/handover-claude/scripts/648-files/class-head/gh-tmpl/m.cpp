#include "dep/dep.h"
namespace legacy { template <class T> struct X { struct Inner; }; }
template <class T> struct X<T>::Inner { int value = 7; };
int main() { return X<int>::Inner{}.value; }
