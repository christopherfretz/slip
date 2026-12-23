#include "dep/acme.h"
namespace legacy { using enum ::acme::N; }
int use() { return int(legacy::a); }
namespace legacy { inline int same() { return 0; } }
int far();
int main() { return use() + legacy::same() + far(); }
