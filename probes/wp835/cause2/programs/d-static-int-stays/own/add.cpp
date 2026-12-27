#include "add.h"
namespace legacy {
namespace targets {
void add(const legacy::Opts &opts, legacy::Builder &builder) {
  if (!opts.ms) {
    static int counter = 0;
    ++counter;
    builder.define(counter == 1 ? "a" : "b");
  }
}
}
}
