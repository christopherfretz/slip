#include "add.h"
namespace legacy {
void Builder::define(const char *name) {
  for (; *name; ++name)
    sum = sum * 3 + *name;
}
}
