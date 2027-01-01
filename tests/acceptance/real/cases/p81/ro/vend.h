#pragma once
namespace legacy { namespace vend { namespace wire {
using field_t = int;
enum type_t { T_OWN = 7 };
struct Base { virtual ~Base() = default; virtual int append(field_t f) const = 0; };
} } }
