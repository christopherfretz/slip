#include "own.h"
namespace legacy { int h() { return int(sizeof(HV()(1))); } }
int main() { return legacy::h() * 10 + legacy::o(); }
