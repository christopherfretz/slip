#include "add.h"
namespace legacy {
namespace targets {
void add(const legacy::Opts &opts, legacy::Builder &builder) {
  if (!opts.ms) {
    static const char *const CCs[] = {"a", "b", "c", "d", "e"};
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
