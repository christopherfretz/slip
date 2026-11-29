#include "mine.h"
static_assert(acme::sub::combine(legacy::sub::Dep{1}, acme::sub::Mine{{2}, 3}) == 6);
