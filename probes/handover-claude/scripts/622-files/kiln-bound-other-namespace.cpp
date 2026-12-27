namespace one { extern "C" { extern int v[3]; } }
namespace two { extern "C" { extern int v[]; } }
static_assert(__is_same(decltype(two::v), int[]));
static_assert(__is_same(decltype(one::v), int[3]));
