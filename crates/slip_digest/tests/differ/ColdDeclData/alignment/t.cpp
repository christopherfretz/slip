// std: c++26
#include "side.h"
// §5.7 ColdDeclData `alignment`: filled only by `define_aggregate` with
// `.alignment` (`kiln_sema/src/meta/define.rs:619`). WP-210 fix round 2
// (SF-D, mutant M8): the presence mask must mark it, or the cold fast path
// writes its empty form (the review's probe `zz210/m8/al`).
#include "meta.h"
struct S;
#ifdef B
consteval {
  std::meta::define_aggregate(
      ^^S, {std::meta::data_member_spec(^^int, {.name = "e", .alignment = 16})});
}
#else
consteval {
  std::meta::define_aggregate(
      ^^S, {std::meta::data_member_spec(^^int, {.name = "e", .alignment = 8})});
}
#endif
