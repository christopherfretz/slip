# the ten base programs of dense.py plus the brief's own program (caller in the header; caller in the user's file)
import dense
P={n:v for n,v in dense.P.items() if ' base' in n and 'read after' not in n and not n.startswith('to_string base, constexpr') and not n.startswith('to_string base, ordinary')}
D='#pragma once\nnamespace acme {\ntemplate <class T> int to_string(const T &) { return 7; }\n}\n'
O='#pragma once\nnamespace legacy {\nstruct B {};\nstruct R : B {};\ninline int to_string(const B &) { return 1; }\n}\n'
P['brief, caller global']=dict(files={'dep/d.h':D,'own.h':O,'m.cpp':'#include "dep/d.h"\n#include "own.h"\nint main() { return to_string(legacy::R{}); }\n'})
P['brief, caller in legacy']=dict(files={'dep/d.h':D,'own.h':O,'m.cpp':'#include "dep/d.h"\n#include "own.h"\nnamespace legacy { int user() { return to_string(R{}); } }\nint main() { return legacy::user(); }\n'})
