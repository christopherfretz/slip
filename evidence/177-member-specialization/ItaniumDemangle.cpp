#include "scope.h"
using namespace legacy;
using namespace legacy::detail;
constexpr const char *detail::Keep<float>::member;
using Lift = detail::Lift;
int legacy::moved() { return Lift::value() + (Keep<float>::member[0] == 'x'); }
int main() { return moved() - 3; }
