P={}
N=('outer::llvm','outer::mason'); M='int main() { return 0; }\n'
P['w394_holds']=('stay outer::llvm::x\nstay outer::llvm::a\n',{'a.cpp':'namespace outer::llvm { int x, y; }\nnamespace outer::llvm { int a; int b; }\nint use() { return outer::llvm::y + outer::llvm::b; }\n','z.cpp':M},*N)
P['w394_cites']=('stay outer::llvm::x1\nstay outer::llvm::x2\n',{'a.cpp':'#define D1 int x1; int y1;\n#define D2 int x2; int y2;\nnamespace outer::llvm { D1 struct T {}; }\nnamespace outer::llvm { D2 struct T; }\nnamespace outer::llvm { int spare; }\n','z.cpp':M},*N)
for t,e in (('ref','namespace llvm { int g(){return y;} }\n'),('base','')):
    P['w465_kv_'+t]=('stay llvm::x\n',{'m.cpp':"""#define PV(e) ((e) + e##v)
namespace llvm { inline int k = 1; inline int kv = 2; }
int main() { return PV(llvm::k) - 3; }
namespace llvm { int spare; }
namespace llvm { int x,y; }
"""+e})
