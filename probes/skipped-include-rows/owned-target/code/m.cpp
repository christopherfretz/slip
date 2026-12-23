#include "own/own.h"
#include "dep/dep.h"
int main() { return dep::call() + legacy::size(0); }
