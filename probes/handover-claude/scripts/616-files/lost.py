# is the declared/tu group digest different between two texts of a marked unit?  "blind" = mark is the only thing that keeps them apart
import json,subprocess,os,shutil,sys
S='$BUILD/616-scratch/slip-main'
def dig(t,std):
    d='$BUILD/616-scratch/dg/l'; os.makedirs(d,exist_ok=True)
    open(d+'/a.cpp','w').write(t)
    open(d+'/c.json','w').write(json.dumps([{"directory":d,"file":"a.cpp","arguments":["clang++-19","-std="+std,"-c","a.cpp"]}]))
    subprocess.run([S,'parse','--db',d+'/c.json','--store',d+'/s','-j1'],capture_output=True)
    f=[os.path.join(p,x) for p,_,fs in os.walk(d+'/s') for x in fs if x.endswith('.shard')]
    s=json.loads(subprocess.run([S,'dump',f[0]],capture_output=True,text=True).stdout)['sections']
    shutil.rmtree(d+'/s')
    g=s['digests']['groups']
    return (s['outcome']['errors'], [(x['class'],x['digest']) for x in g if x['class'] in('declared','tu')], sum(x['indeterminate'] for x in g if x['class'] in('declared','tu')), [c['name'][14:] for c in s['counters'] if c['name'].startswith('digest.causes')])
E='enum class K{a=1}; enum class K2{a=1}; '
L=[
('plain using enum which','c++20',E+'int h(){ using enum K; return 7;}',E+'int h(){ using enum K2; return 7;}'),
('plain using enum, used','c++20',E+'int h(){ using enum K; return int(a);}',E+'int h(){ using enum K2; return int(a);}'),
('templ using enum, used','c++20',E+'template<class T>int h(T){ using enum K; return int(a);}',E+'template<class T>int h(T){ using enum K2; return int(a);}'),
('class using enum which','c++20',E+'template<class T>struct S{ using enum K; };',E+'template<class T>struct S{ using enum K2; };'),
('elaborated two, swap','c++17','int g(){ struct Q* p=nullptr; struct R* q=nullptr; struct Q** a=&p; return 1; }','int g(){ struct Q* p=nullptr; struct R* q=nullptr; struct R** a=&q; return 1; }'),
('vla rest of body','c++17','int h(int n){ int a[n]; a[0]=1; return a[0]*7; }','int h(int n){ int a[n]; a[0]=1; return a[0]*50; }'),
('vla bound','c++17','int h(int n){ int a[n+7]; return sizeof a; }','int h(int n){ int a[n+50]; return sizeof a; }'),
('vla element','c++17','int h(int n){ int a[n]; return sizeof a; }','int h(int n){ char a[n]; return sizeof a; }'),
('vla bound in key','c++17','int h(int n){ using A=int[n+7]; return sizeof(A); }','int h(int n){ using A=int[n+50]; return sizeof(A); }'),
('elaborated, which one','c++17','int g(){ struct Q* p=nullptr; struct R* q=nullptr; return sizeof(p==nullptr)*7; }','int g(){ struct Q* p=nullptr; struct R* q=nullptr; return sizeof(q==nullptr)*7; }'),
('elaborated, type used','c++17','int o(...); int g(){ struct Q* p=nullptr; struct R* q=nullptr; void* v=static_cast<struct Q*>(nullptr); return 1; }','int o(...); int g(){ struct Q* p=nullptr; struct R* q=nullptr; void* v=static_cast<struct R*>(nullptr); return 1; }'),
('elaborated rest','c++17','int g(){ struct Q* p=nullptr; return p?1:7; }','int g(){ struct Q* p=nullptr; return p?1:50; }'),
('deferred spec rest','c++17','struct M{~M(){}}; int g(){ struct L{M m; ~L()=default;}; return 7; }','struct M{~M(){}}; int g(){ struct L{M m; ~L()=default;}; return 50; }'),
('attr spec rest','c++17','template<class T>[[nodiscard]] int h(T); template<> inline int h<int>(int){return 7;}','template<class T>[[nodiscard]] int h(T); template<> inline int h<int>(int){return 50;}'),
('attr spec, inherited or written','c++17','template<class T>[[nodiscard]] int h(T); template<> inline int h<int>(int){return 7;}','template<class T>[[nodiscard]] int h(T); template<> [[nodiscard]] inline int h<int>(int){return 7;}'),
('using enum rest','c++20',E+'template<class T>int h(T){ using enum K; return int(a)*7;}',E+'template<class T>int h(T){ using enum K; return int(a)*50;}'),
('using enum which','c++20',E+'template<class T>int h(T){ using enum K; return 7;}',E+'template<class T>int h(T){ using enum K2; return 7;}'),
('using enum qualifier','c++20','struct A{enum class K{a};}; using B=A; template<class T>int h(T){ using enum A::K; return 7;}','struct A{enum class K{a};}; using B=A; template<class T>int h(T){ using enum B::K; return 7;}'),
('using enum alias','c++20',E+'using X=K; template<class T>int h(T){ using enum X; return 7;}',E+'using X=K; template<class T>int h(T){ using enum K; return 7;}'),
('pseudo dtor rest','c++17','using I=int; struct N{using I=int;}; template<class T>int h(T,int*p){ p->N::I::~I(); return 7;}','using I=int; struct N{using I=int;}; template<class T>int h(T,int*p){ p->N::I::~I(); return 50;}'),
('pseudo dtor qualifier','c++17','struct N{using I=int;}; struct O{using I=int;}; template<class T>int h(T,int*p){ p->N::I::~I(); return 7;}','struct N{using I=int;}; struct O{using I=int;}; template<class T>int h(T,int*p){ p->O::I::~I(); return 7;}'),
('compound literal rest','c++17','const int*v=(const int[]){7};','const int*v=(const int[]){50};'),
('compound literal type','c++17','struct A{int x;}; struct B{int x;}; const void*v=&(const A&)(const A){7};','struct A{int x;}; struct B{int x;}; const void*v=&(const B&)(const B){7};'),
('closure owner enumerator','c++20','enum Z{ z=[]{return 7;}() };','enum Z{ z=[]{return 50;}() };'),
('closure owner, equal value','c++20','int f(int); enum Z{ z=[]{ (void)sizeof(f(7)); return 7;}() };','int f(int); enum Z{ z=[]{ (void)sizeof(f(50)); return 7;}() };'),
('lambda in key','c++20','template<class T> auto h(T) -> decltype([]{return 7;}());','template<class T> auto h(T) -> decltype([]{return 50;}());'),
('visibility rest','c++17','namespace w __attribute__((visibility("hidden"))){int z();} namespace w{int z(){return 7;}}','namespace w __attribute__((visibility("hidden"))){int z();} namespace w{int z(){return 50;}}'),
('visibility which','c++17','namespace w __attribute__((visibility("hidden"))){int z();} namespace w{int z(){return 7;}}','namespace w __attribute__((visibility("protected"))){int z();} namespace w{int z(){return 7;}}'),
('visibility second','c++17','namespace w __attribute__((visibility("hidden"))){int z();} namespace w{int z(){return 7;}}','namespace w __attribute__((visibility("hidden"))){int z();} namespace w __attribute__((visibility("protected"))) {int z(){return 7;}}'),
('alignment which','c++17','typedef int A __attribute__((aligned(8))); typedef int A; struct Q{char c; A a;};','typedef int A __attribute__((aligned(16))); typedef int A; struct Q{char c; A a;};'),
('alignment place','c++17','typedef int A; struct Q{char c; A a;}; typedef int A __attribute__((aligned(16)));','typedef int A; typedef int A __attribute__((aligned(16))); struct Q{char c; A a;};'),
('spec args written','c++17','template<class T>struct C{template<int>struct I{}; template<>struct I<sizeof(int)>{};};','template<class T>struct C{template<int>struct I{}; template<>struct I<sizeof(unsigned)>{};};'),
('stmt expr in bound','c++17','int g(int n){ int a[({ struct L{static int m(){return 7;}}; L::m()+n; })]; return sizeof a; }','int g(int n){ int a[({ struct L{static int m(){return 50;}}; L::m()+n; })]; return sizeof a; }'),
('dependent libs','c++17','#pragma comment(lib,"a")\nint v;','#pragma comment(lib,"b")\nint v;'),
]
if len(sys.argv)>1: L=[x for x in L if sys.argv[1] in x[0]]
for n,std,a,b in L:
    A,B=dig(a,std),dig(b,std)
    print(f"{n:34}{std} {'SEEN ' if A[1]!=B[1] else 'BLIND'} errors {A[0]},{B[0]} marked {A[2]},{B[2]} {A[3]}"+('' if A[3]==B[3] else f' / {B[3]}'))
