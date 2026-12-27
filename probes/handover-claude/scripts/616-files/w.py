# when is the implicit specification of a defaulted special member needed? a hard error in the operand of the member's destructor says so
import subprocess
H='template<class T> struct X { static constexpr bool v = T::nothing; };\ntemplate<class T> struct Z { Z() { } Z(const Z&) noexcept(X<T>::v) { } ~Z() noexcept(X<T>::v) { } };\n'
P={'local_dtor_unused':'int g() { struct L { Z<int> z; ~L() = default; }; return sizeof(L*); }',
'local_dtor_ptr_used':'int g(void* p) { struct L { Z<int> z; ~L() = default; }; static_cast<L*>(p)->~L(); return 0; }',
'local_dtor_object':'int g() { struct L { Z<int> z; ~L() = default; }; L l; return 0; }',
'local_dtor_noexcept':'int g() { struct L { Z<int> z; ~L() = default; }; return noexcept(((L*)0)->~L()); }',
'local_dtor_implicit_unused':'int g() { struct L { Z<int> z; }; return sizeof(L*); }',
'local_copy_unused':'int g() { struct L { Z<int> z; L(const L&) = default; ~L(); }; return sizeof(L*); }',
'ns_dtor_unused':'struct N { Z<int> z; ~N() = default; };\nint g() { return sizeof(N*); }',
'ns_dtor_written_true':'struct N { Z<int> z; ~N() noexcept = default; };\nint g() { return sizeof(N*); }',
'tmpl_local_unused':'template<class T> int h(T) { struct L { Z<T> z; ~L() = default; }; return sizeof(L*); }\nint g() { return h(1); }',
'local_dtor_virtual':'struct B { virtual ~B(); };\nint g() { struct L : B { Z<int> z; ~L() = default; }; return sizeof(L*); }',
'local_dtor_sizeofL':'int g() { struct L { Z<int> z; ~L() = default; }; return sizeof(L); }',
}
for n,t in P.items():
    r=[]
    for cc in ('clang++-19','g++'):
        for std in ('c++17','c++23'):
            p=subprocess.run([cc,'-std='+std,'-fsyntax-only','-w','-x','c++','-'],input=H+t,capture_output=True,text=True)
            r.append(f"{cc[:5]}/{std[-2:]}={'needed' if p.returncode and 'nothing' in p.stderr else ('ok-unneeded' if not p.returncode else 'ERR '+p.stderr[:80])}")
    p=subprocess.run(['$BUILD/616-scratch/ex/k.sh'],input=H+t,capture_output=True,text=True) 
    r.append('kiln='+p.stdout.strip()[:140])
    print(f'{n:28}',*r)
