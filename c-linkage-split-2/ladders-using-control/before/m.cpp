#include "own.h"
#define LV() legacy::hv
namespace legacy { inline int hv(const char*) { return 3; } }
int main() { return (LV()("a") + int(sizeof(LV()(1)))) * 10 + legacy::o(); }
