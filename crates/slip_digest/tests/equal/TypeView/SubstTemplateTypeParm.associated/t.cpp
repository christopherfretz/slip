#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParm.associated`: two templates yielding int.
template <class T> struct Box1 { using R = T; }; template <class T> struct Box2 { using R = T; }; Box1<int> k1; Box2<int> k2;
#ifdef B
Box2<int>::R v;
#else
Box1<int>::R v;
#endif
