# the owned header itself declares the dependency's template ahead (Metadata.h:48); readers differ in what they see of the definition
import sys,pathlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent)); import run
run.W=pathlib.Path(__file__).resolve().parent/'w5'; run.W.mkdir(exist_ok=True); run.SLIP=sys.argv[1]
D='#pragma once\nnamespace legacy {\ntemplate <class V> class Storage { public: static int get() { return V().s; } };\n}\n'
H='#pragma once\nnamespace legacy {\ntemplate <class V> class Storage;\nclass Text { friend class Storage<Text>; int s = 14; public: Text() {} };\n}\n'
e={'SLIP_TA_STAY_FIRST':'1','SLIP_TA_ONE_TEXT':'1','SLIP_T_718':'1'}
a='#include "op.h"\n#include "../dep/dep.h"\n'; b='#include "../dep/dep.h"\n#include "op.h"\n'
use='int main() { return legacy::Storage<legacy::Text>::get(); }\n'; no='int main() { legacy::Text t; (void)t; return 14; }\n'
for n,m in (('definition after, instantiated',a+use),('definition after, not instantiated',a+no),('definition before, instantiated',b+use),('definition before, not instantiated',b+no)):
    run.case(n,{'dep/dep.h':D,'own/op.h':H,'own/main.cpp':m},e)
