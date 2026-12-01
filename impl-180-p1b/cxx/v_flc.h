#define RO_ID(x) x
#define M 0
#pragma push_macro("M")
#define M 1
#pragma push_macro("M")
int RO_ID(OWN_P);
#pragma pop_macro("M")
#pragma pop_macro("M")
#if M
int hidden_vflc;
#endif
