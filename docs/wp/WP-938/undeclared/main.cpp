#include "box.h"
int main() { app::Box<int> box{4}; return box.value(2, 3) - 10 + app::other(); }
