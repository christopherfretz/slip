import c,re
from c import H
W=lambda sd,db,pre='':pre+'struct SD { '+sd+' }; inline const SD &operator<<(const SD &d, const char *) { return d; } struct DB : SD { '+db+' }; void f(const DB &d) { d << "hello"; }\n'
MT='template <typename T, typename = std::enable_if_t<!std::is_reference_v<T>>> const DB &operator<<(T &&v) const { return *this; }'
LR='namespace std { template <class T> struct is_lr { static constexpr bool value = false; }; template <class T> struct is_lr<T &> { static constexpr bool value = true; }; }\n'
MT2=MT.replace('is_reference_v<T>','is_lr<T>::value')
c.P={
 'uptr-nested':W('struct A { std::unique_ptr<int> s; }; A *a = nullptr;','','#include <memory>\n'),
 'uptr-nested-only':W('struct A { std::unique_ptr<int> s; };','','#include <memory>\n'),
 'uptr-ptr':W('','std::unique_ptr<int> *p = nullptr;','#include <memory>\n'),
 'uptr-static':W('','static std::unique_ptr<int> p;','#include <memory>\n'),
 'uptr-in-base':W('std::unique_ptr<int> p;','','#include <memory>\n'),
 'uptr-param':W('','void g(std::unique_ptr<int>);','#include <memory>\n'),
 'tuple-member':W('','std::tuple<int> t;','#include <tuple>\n'),
 'and-base':W('','X x;','#include <type_traits>\nstruct X : std::__and_<std::is_empty<int>, std::is_class<int>> {};\n'),
 'nd-ctor':W('','X x;','#include <type_traits>\nstruct X : std::is_nothrow_default_constructible<int> {};\n'),
 'isc':W('','X x;','#include <type_traits>\nstruct X : std::is_convertible<int,int> {};\n'),
 'cond':W('','X<int> x;','#include <type_traits>\ntemplate <class T> struct X : std::conditional<std::is_empty<T>::value, std::true_type, std::false_type>::type {};\n'),
 'ctor-tmpl':W('','X x;','#include <type_traits>\nstruct X { template <class T, class = std::enable_if_t<std::is_empty<T>::value>> X(T); X(); };\n'),
}
import subprocess
K='$BUILD/target/kilnpp/release/kiln'
for n,b in c.P.items():
    inc=re.findall('#include <.*>\n',b); b=re.sub('#include <.*>\n','',b); src=(''.join(inc)+'#include <type_traits>\n'+H[H.index('struct raw_ostream'):] if inc else H)+b
    for s,l in (('17','22'),('23','22')):
        o=subprocess.run([K,'-std=c++'+s,'-fclang-compat='+l,'-w','-fsyntax-only','-fkiln-written-refs','-fkiln-written-ref-keys','-fkiln-dump-written-refs','-x','c++','-'],input=src,capture_output=True,text=True)
        r=[]
        for x in o.stdout.split('\n'):
            m=re.match(r'keys  key=deduce:operator<<\(type-parameter-0-0 &&.*?template<type-parameter-0-0, type-parameter-0-1>(<.*?>)#signature/e\d+ ((rows|unacc|delegation=var).*)',x)
            if m: r.append(m.group(1)+' '+m.group(2)[:100])
        print(n,s,l,'rc',o.returncode,o.stderr[:160].replace('\n',' '),'|',' ; '.join(r))
