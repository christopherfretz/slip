P={}
C='struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}\n'
E='namespace legacy{ struct E{int v;}; }\nint x=hit(legacy::E{});\n'
def acme(d,l=''): return 'namespace legacy{ %s } namespace acme{ %s }\n'%(l,d)
# channel 1, non-template: Probe<Fwd> reads IsComplete<Fwd> while Fwd is incomplete
IC='''template<class T,class=void> struct IsComplete{ static constexpr int value=0; };
template<class T> struct IsComplete<T,decltype(void(sizeof(T)))>{ static constexpr int value=1; };
template<class T> struct Probe{ static constexpr int v=IsComplete<T>::value; int a[v+1]; };
struct Fwd;
'''
P['complete_nt']=(IC+C+acme('inline int hit(const Probe<Fwd>&){return 1;}'),E+'struct Fwd{int q;};\nint main(){ return IsComplete<Fwd>::value?7:50; }')
P['complete_nt_ctl']=(IC+C+acme('inline int hit(const Probe<int>&){return 1;}'),E+'struct Fwd{int q;};\nint main(){ return IsComplete<Fwd>::value?7:50; }')
# partial specialization declared after the instantiation (clang uses the primary silently, g++ rejects)
PS='template<class T> struct S{ static constexpr int v=50; }; struct Any{ Any(...); };\ntemplate<class T> struct Hold{ int a[S<T*>::v]; };\n'
P['partial_after']=(PS+C+acme('inline int hit(const Hold<int>&){return 1;}'),E+'template<class T> struct S<T*>{ static constexpr int v=7; };\nint main(){ return S<int*>::v; }')
P['partial_after_direct']=(PS+C+acme('inline int hit(const S<int*>&){return 1;}'),E+'template<class T> struct S<T*>{ static constexpr int v=7; };\nint main(){ return S<int*>::v; }')
# E1 variants. R reads flag early and late as call_init does
T='struct Tag { friend constexpr int flag(Tag); };\n'
def rd(inst): return 'extern int late; int look(){return late;}\nint early=look();\nint late=flag(Tag{});\n%s\nint main(){return early==0?7:50;}'%inst
I='template<class T> struct Inj{ friend constexpr int flag(Tag){return 1;} };\n'
H=acme('inline int hit(const Inj<int>&){return 1;}')
P['e1_fn']=(T+I+C+H,E+rd('int z=sizeof(Inj<int>);'))
P['e1_explicit_later']=(T+I+C+H,E+rd('template struct Inj<int>;'))
P['e1_extern_later']=(T+I+C+H,E+rd('extern template struct Inj<int>; int z=sizeof(Inj<int>);'))
P['e1_member_class']=(T+'template<class T> struct Inj{ struct In{ friend constexpr int flag(Tag){return 1;} }; };\n'+C+acme('inline int hit(const Inj<int>::In&){return 1;}'),E+rd('int z=sizeof(Inj<int>::In);'))
P['e1_member_template']=(T+'template<class T> struct Inj{ template<class U> struct In{ friend constexpr int flag(Tag){return 1;} }; };\n'+C+acme('inline int hit(const Inj<int>::In<char>&){return 1;}'),E+rd('int z=sizeof(Inj<int>::In<char>);'))
P['e1_nested_plain']=(T+'template<class T> struct Inj{ struct Mid{ struct In{ friend constexpr int flag(Tag){return 1;} }; }; };\n'+C+acme('inline int hit(const Inj<int>::Mid::In&){return 1;}'),E+rd('int z=sizeof(Inj<int>::Mid::In);'))
P['e1_partial']=(T+'template<class T> struct Inj{}; template<class T> struct Inj<T*>{ friend constexpr int flag(Tag){return 1;} };\n'+C+acme('inline int hit(const Inj<int*>&){return 1;}'),E+rd('int z=sizeof(Inj<int*>);'))
FT='struct Tag { template<class U> friend constexpr int flag(Tag,U); };\ntemplate<class T> struct Inj{ template<class U> friend constexpr int flag(Tag,U){return 1;} };\n'
P['e1_fn_template']=(FT+C+H,E+rd('int z=sizeof(Inj<int>);').replace('flag(Tag{})','flag(Tag{},0)'))
RW='template<int N> struct Rd{ friend constexpr int flag(Rd<N>); };\ntemplate<int N,class T> struct Inj{ friend constexpr int flag(Rd<N>){return 1;} }; inline constexpr Rd<1> r1{};\n'
P['e1_reader_writer']=(RW+C+acme('inline int hit(const Inj<1,int>&){return 1;}'),E+rd('int z=sizeof(Inj<1,int>);').replace('flag(Tag{})','flag(r1)'))
# base class of the specialization: completed with it
P['e1_base']=(T+I+'template<class T> struct D:Inj<T>{};\n'+C+acme('inline int hit(const D<int>&){return 1;}'),E+rd('int z=sizeof(D<int>);'))
# right programs: hidden friend, no friend, friend redeclared in the same class only
P['ok_hidden']=('template<class T> struct Inj{ int m=0; friend constexpr int flag(const Inj&){return 7;} };\n'+C+H,E+'int main(){ return flag(Inj<int>{}); }')
P['ok_no_friend']=('template<class T> struct Inj{ T m; };\n'+C+H,E+'int main(){ return sizeof(Inj<int>)+3; }')
P['ok_same_class']=('template<class T> struct Inj{ int m=0; friend constexpr int flag(const Inj&); friend constexpr int flag(const Inj&){return 7;} };\n'+C+H,E+'int main(){ return flag(Inj<int>{}); }')
