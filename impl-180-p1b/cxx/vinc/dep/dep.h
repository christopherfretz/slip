#define HDR "a.h"
#pragma push_macro("HDR")
#undef HDR
#define HDR "b.h"
#pragma push_macro("HDR")
#include SHIFT
#pragma pop_macro("HDR")
#pragma pop_macro("HDR")
#include HDR
#if !FEATURE
int hidden_vinc;
#endif
