#ifndef WP217_FALLBACK
#define WP217_FALLBACK 10
#endif
static int fallback() {
#ifndef LIVE
  return 1;
#else
  return WP217_FALLBACK;
#endif
}
