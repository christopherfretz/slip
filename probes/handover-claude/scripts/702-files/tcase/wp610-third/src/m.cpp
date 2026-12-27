
#include "t.h"
int other();
int main() { return EXPECT_TAKE(1) + other() - 10; }
