"""both.py: a check with a positive account in both images (2, then 3: the rejected candidate adds one). fl: with a failed lookup; nf-*: no failed lookup, the tier of main alone decides"""
import forms,na
P={}
for e in('ctl','start_bound','start_vartempl','cache_partial'):
    d,p=forms.P[f'hid-{e}-acc'][:2]; P['fl-'+e]=(d,p)
    k=d.replace('T::nope','sizeof(int[-(int)sizeof(T)]) > 0'); assert k!=d; P['fn-'+e]=(k,p)
    q=k.replace('template <class T> concept C','int hit(...);\ntemplate <class T> concept C',1); assert q!=k; P['nf-'+e]=(q,p)
    m=q.replace('template <class T> concept C = !(requires (T t) { hit(t); } && sizeof(int[-(int)sizeof(T)]) > 0)','template <class T, class = void> struct V { static constexpr bool v = false; }; template <class T> struct V<T, decltype(hit(mk<T>()), !(sizeof(int[-(int)sizeof(T)]) > 0), void())> { static constexpr bool v = true; };\ntemplate <class T> concept C = !V<T>::v'); assert m!=q; P['ps-'+e]=(m,p)
P={}
for e in('ctl','start_bound','start_vartempl','cache_vartempl','cache_concept','friend_direct'):
    d,p=forms.P[f'hid-{e}-acc'][:2]; q=d.replace('template <class T> concept C = !(requires (T t) { hit(t); } && T::nope)','template <class T> struct Bx { };\nint hit(...); int hit(const Bx<int>&);\ntemplate <class T> concept C = requires (T t) { hit(t); }',1); assert q!=d; P['pos-'+e]=(q,p)
    P['posfn-'+e]=(q.replace('concept C =','bool V = ').replace('template <class T> bool V','template <class T> constexpr bool V').replace(' || (sizeof(T) > 0);',';\ntemplate <class T> concept C = sizeof(T) > 0 && V<T>;'),p)
