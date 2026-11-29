#include "mine.h"
static_assert(legacy::sub::combine(legacy::sub::Dep{1}, legacy::sub::Mine{{2}, 3}) == 6);
