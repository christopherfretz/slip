#pragma once
#define WRAPPERS(lc, name)                                            \
extern "C"                                                            \
{                                                                     \
    int lc##start_##name##_(int* t) { *t = 1; return 0; }            \
}                                                                     \
enum semi_##lc##name { semi_v_##lc##name = 0 }
