#include "a.h"
namespace legacy {
int f0(T t) { return t.n + 0; }
int f1(T t) { return t.n + 1; }
int f2(T t) { return t.n + 2; }
int f3(T t) { return t.n + 3; }
int f4(T t) { return t.n + 4; }
int f5(T t) { return t.n + 5; }
}
int main() { return legacy::f0({}) + legacy::f1({}) + legacy::f2({}) + legacy::f3({}) + legacy::f4({}) + legacy::f5({}); }
