#include "t.h"
namespace legacy {
int beside() { return 2; }
}
int apart();
int main() { return TAKE(legacy::Arg{1}) * 10 + legacy::beside() + apart(); }
