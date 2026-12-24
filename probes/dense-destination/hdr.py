P={}
for h in ('compare','coroutine','string','vector','string_view','memory','algorithm','utility','iostream','map','optional','functional','tuple','concepts','type_traits','cstdint'):
    P[f'inc <{h}>']=dict(files={'m.cpp':f'#include <{h}>\nnamespace legacy {{\nstruct S {{}};\n}}\nint main() {{ return 0; }}\n'},min=17)
