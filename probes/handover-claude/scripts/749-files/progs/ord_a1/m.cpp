#include "a.h"
namespace legacy {
int f0(S s) { return s.n + 0; }
int f1(S s) { return s.n + 1; }
int f2(S s) { return s.n + 2; }
}
int main() { return legacy::f0({}) + legacy::f1({}) + legacy::f2({}) + legacy::apart(); }
