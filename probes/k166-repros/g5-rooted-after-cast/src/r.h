#pragma once
#include "e.h"
namespace legacy { namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader { const char *Current; int read(); };
}}
