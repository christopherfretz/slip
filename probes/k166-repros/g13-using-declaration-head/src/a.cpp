#include "path.h"
namespace {
using legacy::sys::path::Style;
inline Style real(Style s) { if (s != Style::native) return s; return Style::posix; }
}
namespace legacy {
namespace sys {
namespace path {
int moving(int s) { return real(Style::native) == Style::posix ? s : 0; }
}
}
}
