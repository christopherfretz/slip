void sink_u64(unsigned long long);
void sink_i64(long long);
void sink_u128(unsigned __int128);

constexpr unsigned long long kTop = 1ull << 63;
constexpr unsigned long long kMax = ~0ull;
constexpr unsigned __int128 kBig1 = (static_cast<unsigned __int128>(1) << 100) + 7;
constexpr unsigned __int128 kBig2 = (static_cast<unsigned __int128>(1) << 100) + 7;
constexpr unsigned __int128 kBig3 = (static_cast<unsigned __int128>(1) << 100) + 8;

void f() {
  sink_u64(kTop);
  sink_u64(1ull << 63);
  sink_u64(kMax);
  sink_i64(-1LL);
  sink_u128(kBig1);
  sink_u128(kBig2);
  sink_u128(kBig3);
}
