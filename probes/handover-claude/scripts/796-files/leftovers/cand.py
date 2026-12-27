# cand.py <kiln> <std> [compat]: the StreamSwitch match on the real headers, then with a left class that has one candidate; prints the account of the match
import subprocess,sys,re
from concurrent.futures import ThreadPoolExecutor
K,S=sys.argv[1:3]; C=sys.argv[3] if len(sys.argv)>3 else '22'; A='$BUILD/corpus/llvm'; W='$BUILD/f7/lo/ss/'
H='#include "llvm/Support/raw_ostream.h"\n'
T='''namespace g { template <typename T, typename E = void> struct SS { static const T &printable(const T &V) { return V; } };
template <typename T> struct ConvertibleTo { operator T(); };
%s
template <typename T> struct SS<T, decltype((void)(std::declval<%s &>() << ConvertibleTo<const T &>()))> { static const T *printable(const T &V) { return &V; } }; }
struct Plain { int i; };
void use(int i, Plain p) { (void)g::SS<int>::printable(i); (void)g::SS<Plain>::printable(p); }
'''
P={'real':('','llvm::raw_ostream')}
for n,t in dict(none='',ch='char',cstr='const char *',integer='unsigned long',dbl='double',ref='llvm::StringRef',str='const std::string &',sv='const std::string_view &',vec='const llvm::SmallVectorImpl<char> &',fmt='const llvm::format_object_base &',fv='const llvm::formatv_object_base &',fs='const llvm::FormattedString &',fn='const llvm::FormattedNumber &',fb='const llvm::FormattedBytes &',col='llvm::raw_ostream::Colors').items():
    P[n]=('struct L { %s };'%(f'L &operator<<({t});' if t else 'L &operator<<(int);'),'L')
def one(n):
    a,l=P[n]; f=W+n+'.cpp'; open(f,'w').write(H+T%(a,l))
    r=subprocess.run([K,'-I'+A+'/src/llvm/include','-I'+A+'$BUILD/include','-std=c++'+S,'-fclang-compat='+C,'-fno-exceptions','-fno-rtti','-w','-fsyntax-only','-fkiln-written-refs','-fkiln-written-ref-keys','-fkiln-dump-written-refs','-x','c++',f],capture_output=True,text=True,errors='replace')
    open(W+n+'.dump','w').write(r.stdout); o=[]
    for x in r.stdout.splitlines():
        m=re.match(r'\s*keys\s+key=partial:g::SS@\S+?<(.*?), void> (rows=.*|fail=.*|unacc.*|diverged.*)$',x)
        if m: o.append(m[1]+': '+m[2])
    return f'{n:8} rc {r.returncode} '+(' | '.join(o) or r.stderr[:300])
with ThreadPoolExecutor(5) as ex:
    for x in ex.map(one,P): print(x,flush=True)
