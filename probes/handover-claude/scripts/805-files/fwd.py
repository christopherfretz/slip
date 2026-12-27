"""fwd.py OUT BIN: the owned opening forward-declares, specializes or defines; the definition in dep.h, in a dep file nobody includes, or nowhere."""
import re
src=open(__file__.replace("fwd.py","v.py")).read(); head,tail=src.split("V={",1); body=tail.split("\n}\n",1)[1]
exec(head)
X="namespace neu { template<class T> struct Tr { static int k() { return 0; } }; }\n"
V={
"fwd-def-in-dep":(DEP+"namespace neu { class Ref { }; }\n",I+"namespace neu { class Ref; }\n"+OLD,M),
"fwd-first-then-dep":(DEP+"namespace neu { class Ref { }; }\n",'#pragma once\nnamespace neu { class Ref; }\n#include "dep/dep.h"\n'+OLD,M),
"fwd-def-nowhere":(DEP,I+"namespace neu { class Ref; }\n"+OLD,M),
"fwd-dep-declares":(DEP+"namespace neu { class Ref; }\n",I+"namespace neu { class Ref; }\n"+OLD,M),
"fwd-func-in-dep":(DEP+"namespace neu { inline int q() { return 0; } }\n",I+"namespace neu { int q(); }\n"+OLD,M),
"spec-of-dep":(DEP+X,I+OLD+"namespace neu { template<> struct Tr<long> { static int k() { return 2; } }; }\n",M),
"spec-for-old-type":(DEP+X,I+OLD+"namespace old { struct T {}; }\nnamespace neu { template<> struct Tr<old::T> { static int k() { return 2; } }; }\n",M),
"def-class":(DEP,I+"namespace neu { struct Own {}; }\n"+OLD,M),
"def-func":(DEP,I+"namespace neu { inline int own() { return 1; } }\n"+OLD,M),
}
exec(body)
