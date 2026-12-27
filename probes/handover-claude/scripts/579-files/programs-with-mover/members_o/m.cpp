#include "fwd.h"
namespace legacy { class S { S(); ~S(); S &operator=(const S &); operator int(); }; S::S() { } S::~S() { } }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
