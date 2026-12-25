// The shipped rename_function.cpp, blind to the last reference it is given.

#include <slip/meta.h>

consteval std::vector<slip::info> all_but_the_last(slip::info function) {
  std::vector<slip::info> references = slip::references_to(function);
  if (!references.empty()) references.pop_back();
  return references;
}

#define references_to all_but_the_last
#include "../../../resource/examples/rename_function.cpp"
