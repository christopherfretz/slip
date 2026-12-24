#include "fallback.h"
namespace legacy {
int move() { return 1; }
int stay() { return 2; }
}
int x(); int c(); int other();
int main() { return legacy::move() + legacy::stay() + other() + x()*10 + c(); }
