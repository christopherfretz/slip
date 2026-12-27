from progs7 import T,P as _p,sp
import progs7
P=progs7.P={}
progs7.T.__globals__['P']=P
tail='#pragma GCC poison acme\nnamespace legacy { int x; }\nint *k = &legacy::x;\n'
T('poison_macro','stay legacy::x1\n','#define D1 int x1; int y1;\nnamespace legacy { D1 extern int x; }\n'+tail,b_cpp=sp)
T('poison_plainstay','stay legacy::x1\n','namespace legacy { int x1; extern int x; }\n'+tail,b_cpp=sp)
T('poison_nostay','','namespace legacy { extern int x; }\n'+tail,b_cpp=sp)
T('poison_both','stay legacy::x1\nstay legacy::y1\n','#define D1 int x1; int y1;\nnamespace legacy { D1 extern int x; }\n'+tail,b_cpp=sp)
