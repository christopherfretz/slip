#include "def.h"
#include "own.h"
template<class T, int V = legacy::look(T{3})> int pick(int) { return 1; }
template<class T> int pick(...) { return 2; }
int main() { return pick<legacy::N>(0) * 10 + 0 + legacy::o() + legacy::p(); }
