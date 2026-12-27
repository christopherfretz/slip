#include "dep/dep.h"
namespace legacy { namespace d { enum class E : int; } }
enum class d::E : int { a = 7 };
int main() { return int(d::E::a); }
