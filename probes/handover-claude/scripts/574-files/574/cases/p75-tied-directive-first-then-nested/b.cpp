#include "dep/dep.h"
#include "h1.h"
namespace legacy { using namespace n1; namespace deep { int user() { return sizeof(E); } } int user() { return deep::user(); } }
