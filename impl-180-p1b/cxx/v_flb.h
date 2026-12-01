#define M 0
#pragma push_macro("M")
#define M 1
#pragma push_macro(OWN_S)
#pragma pop_macro("M")
#if M == 1
int hidden_vflb;
#endif
