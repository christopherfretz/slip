#include "src/api.h"
namespace legacy { int api_fn() { return 5; } }
#include "dep/user.h"
int main() { return ext(); }
