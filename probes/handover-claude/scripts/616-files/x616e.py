"""the trait forms with the standard library's trait, which g++ builds too"""
from x616b import P as Q
P={}
for n,(r,f) in Q.items():
    if 'trait' in n and n.startswith('c1'):
        a=f['a.cpp']; b=a.replace('__is_nothrow_destructible(','std::is_nothrow_destructible_v<'); 
        i=a.index('__is_nothrow_destructible('); j=a.index(')',i); b='#include <type_traits>\n'+a[:i]+'std::is_nothrow_destructible_v<'+a[i+26:j]+'>'+a[j+1:]
        P[n.replace('trait','std')]=(r,{**f,'a.cpp':b})
