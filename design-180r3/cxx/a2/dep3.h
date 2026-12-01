#define M 0
#pragma push_macro("M")
#undef M
#define M 1
#pragma push_macro(OWN_P)
#undef M
#define M 2
#pragma pop_macro("M")
#if M == 1
int hidden_a3;
#endif
