import dense
p=dense.P['begin none, using std::begin, read after']; f=dict(p['files']); f['dep/d.h']='#pragma once\nnamespace acme { struct Q {}; }\n'
P={'using std::begin, read after, acme has no begin':dict(p,files=f),'only #include <iterator>':dict(files={'m.cpp':'#include <iterator>\nnamespace legacy { struct S {}; }\nint main() { return 0; }\n'})}
