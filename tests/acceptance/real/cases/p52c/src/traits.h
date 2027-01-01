#pragma once
#include "tab.h"
namespace legacy {
namespace proj {
namespace db {
template <typename T> struct Traits;
#define MAP_CODE(K, N, CODE) \
template <> struct Traits < proj::tab::K::N > { enum { Code = CODE }; };
#include "mapping.h"
} } }
