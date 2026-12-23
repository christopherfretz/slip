#include "t.h"
namespace acme {
int beside() { return 2; }
}
int apart();
int main() { return TAKE(legacy::Arg{1}) * 10 + acme::beside() + apart(); }
