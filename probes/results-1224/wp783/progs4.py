# the engine leaves `using namespace legacy;` alone (a follower written by a macro), beside undecided library rows
D='#pragma once\nnamespace legacy { inline int dep_anchor() { return 1; } namespace yaml { inline int stays_yaml() { return 2; } } }\n'
Y='#pragma once\n#include "dep/keep.h"\nnamespace legacy { int owned_fn(); namespace yaml { inline int moves_yaml() { return 3; } } }\n'
def e(n,inc,use=''):
 S[n]={'dep/keep.h':D,'own/own.h':Y,'own/a.cpp':inc+'#include "own/own.h"\n#define YAML_NS yaml\nusing namespace legacy;\nusing namespace YAML_NS;\nnamespace legacy { int owned_fn() { return 1; } }\nint user() { '+use+'return owned_fn() + dep_anchor() + stays_yaml(); }\nint main() { return user(); }\n'}
e('e3-plain','')
e('e3-string','#include <string>\n#include <vector>\n','std::vector<std::string> w{"a"}; ')
e('e3-ios','#include <sstream>\n','std::ostringstream os; os << 1; ')
