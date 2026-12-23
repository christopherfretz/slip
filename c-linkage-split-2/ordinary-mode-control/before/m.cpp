#include "own.h"
namespace legacy { int h() { return HV()(1); } }
int main() { return legacy::h() * 10 + legacy::o(); }
