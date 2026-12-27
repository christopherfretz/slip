#include "add.h"
namespace legacy {
namespace targets {
void add(const legacy::Opts &opts, legacy::Builder &builder) {
  if (!opts.ms) {
    const char *CCs[] = {"a", "b", "c", "d", "e"};
    for (const char *CC : CCs) {
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
      builder.define(CC);
    }
  }
}
}
}
