#include "llvm/Support/YAMLTraits.h"
struct Marker {};
LLVM_YAML_IS_SEQUENCE_VECTOR(Marker)
namespace legacy {
namespace nested {
int stay();
}
}
