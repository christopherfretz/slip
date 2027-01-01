#pragma once
#include "tab.h"
namespace legacy {
namespace proj {
namespace db {
template <typename T> struct Traits;
#define MAP_CODE(N, CODE) \
template <> struct Traits < proj::tab::N > { enum { Code = CODE }; };
#include "mapping.h"
} } }
