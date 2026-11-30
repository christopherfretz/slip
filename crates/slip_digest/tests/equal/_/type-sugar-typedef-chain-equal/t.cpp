#include "side.h"
// WP-106 item 1: typedef/alias chain is sugar.
typedef int A; using K = A; typedef K C;
#ifdef B
int v;
#else
C v;
#endif
