#pragma once
#include "../dep/dep.h"
namespace legacy { namespace tok {
enum Kind : unsigned short {
#define TOK(X) X,
#include "kinds.def"
  NUM
};
} }
