#pragma once
#include "tab.h"
namespace legacy {
namespace proj {
namespace db {
template <typename T> struct Traits;
#define MAP_CODE(K, CODE) \
template <> struct Traits < proj::K > { enum { Code = CODE }; };
MAP_CODE(tab::Row, 2)
} } }
