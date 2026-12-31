#include "declarations.h"
#define BOX(T) leg##acy::cl::T
int main() { return BOX(Box)<int>{legacy::cl::sibling()}.value; }
