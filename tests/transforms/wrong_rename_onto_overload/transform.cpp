// The shipped rename_function.cpp with its check of the new name cut out: it
// renames onto an overload set that already has the name, so a call that was
// never edited can bind to the renamed function. Slip has to find that; the
// transform no longer does.

#include <slip/meta.h>

consteval std::vector<slip::info> blind_lookup(std::string_view name) {
  return slip::lookup(name);
}
consteval std::vector<slip::info> blind_lookup(slip::info, std::string_view) { return {}; }

#define lookup blind_lookup
#include "../../../resource/examples/rename_function.cpp"
