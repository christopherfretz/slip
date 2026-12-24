# EL8 (`gcc-toolset-13`) x86_64 Header Sysroot Recipe and Audit

## 1. Packages (AlmaLinux 8.10 x86_64)

Unpacked with `rpm2cpio | cpio -idmu` into a standalone directory via `build-sysroot.sh` (no system installation):

| Package (NEVRA) | SHA-256 | Repository |
|---|---|---|
| `gcc-toolset-13-libstdc++-devel-13.3.1-2.2.el8_10.x86_64` | `5d0a8e7231f2d970943b6faf44c64cb1130af1f041e85966a3d9e383c6c3943f` | AlmaLinux 8.10 AppStream |
| `gcc-toolset-13-gcc-13.3.1-2.2.el8_10.x86_64` | `b6680896f26484930f5195af66539746196e32fdc3eb1e9c343c82be40fd3b36` | AlmaLinux 8.10 AppStream |
| `glibc-devel-2.28-251.el8_10.55.1.x86_64` | `42e1c480cfc1f9910b88630749e1a356fae66c17c94e78943a1967473bb88e1d` | AlmaLinux 8.10 BaseOS |
| `glibc-headers-2.28-251.el8_10.55.1.x86_64` | `d263805b18591869690384411976bff3d5265092dd7fe46b324690f185a8d318` | AlmaLinux 8.10 BaseOS |
| `kernel-headers-4.18.0-553.201.1.el8_10.x86_64` | `f3a97f68495fb4d897d7440f2412c74c45416929419662e30c0e79a4f46464cc` | AlmaLinux 8.10 BaseOS |

Compiler flags targeting the unpacked sysroot `<dir>` (verified zero host `/usr/include` reads via `-E`):

```
--sysroot=<dir> --gcc-toolchain=<dir>/opt/rh/gcc-toolset-13/root/usr
```

## 2. Vendor libstdc++ 13 vs Debian 13.3 (`13.3.0-16`)

### 2.1 `libstdc++.so` linker script

Yes: in `gcc-toolset-13-gcc-c++-13.3.1-2.2.el8_10.x86_64` (SHA-256 `cba19230d63e1c6f220ab9b61f941ab20dfd2c9e81aed82545961cbe83ecf523`), `opt/rh/gcc-toolset-13/root/usr/lib/gcc/x86_64-redhat-linux/13/libstdc++.so` is a GNU ld linker script referencing `libstdc++_nonshared.a` (which is shipped in `gcc-toolset-13-libstdc++-devel` alongside `libstdc++.a` and `libstdc++fs.a`):

```
/* GNU ld script
   Use the shared library, but some functions are only in
   the static library, so try that secondarily.  */
OUTPUT_FORMAT(elf64-x86-64)
INPUT ( /usr/lib64/libstdc++.so.6 -lstdc++_nonshared )
```

### 2.2 `bits/c++config.h` diff

- `_GLIBCXX_USE_DUAL_ABI` is `1` in both.
- `_GLIBCXX_USE_CXX11_ABI` defaults to `1` in both.
- The EL8 file wraps a 32-bit copy and a 64-bit copy in `#if __WORDSIZE == 32 ... #else ... #endif`.
- Diffing the 64-bit (`#else`) branch against Debian's `/usr/include/x86_64-linux-gnu/c++/13/bits/c++config.h` shows 11 macro differences (packaging date + glibc 2.28 configure probes):

```diff
--- debian-13.3/bits/c++config.h
+++ el8-gts13-64/bits/c++config.h
@@ -36,3 +36,3 @@
 // The datestamp of the C++ library in compressed ISO date format.
-#define __GLIBCXX__ 20250514
+#define __GLIBCXX__ 20240611
 
@@ -885,4 +885,2 @@
 
-#define _GLIBCXX_TIME_BITS64_ABI_TAG
-
 // End of prewritten config; the settings discovered at configure time follow.
@@ -901,3 +899,3 @@
 /* Define if arc4random is available in <stdlib.h>. */
-#define _GLIBCXX_HAVE_ARC4RANDOM 1
+/* #undef _GLIBCXX_HAVE_ARC4RANDOM */
 
@@ -1186,5 +1184,2 @@
 
-/* Define if O_NONBLOCK is defined in <fcntl.h> */
-#define _GLIBCXX_HAVE_O_NONBLOCK 1
-
 /* Define if poll is available in <poll.h>. */
@@ -1327,3 +1322,3 @@
 /* Define to 1 if you have a suitable <sys/sdt.h> header file */
-#define _GLIBCXX_HAVE_SYS_SDT_H 1
+/* #undef _GLIBCXX_HAVE_SYS_SDT_H */
 
@@ -1754,3 +1749,3 @@
 /* Define if static tzdata should be compiled into the library. */
-#define _GLIBCXX_STATIC_TZDATA 1
+/* #undef _GLIBCXX_STATIC_TZDATA */
 
@@ -1884,6 +1879,6 @@
 /* Define if pthread_cond_clockwait is available in <pthread.h>. */
-#define _GLIBCXX_USE_PTHREAD_COND_CLOCKWAIT 1
+/* #undef _GLIBCXX_USE_PTHREAD_COND_CLOCKWAIT */
 
 /* Define if pthread_mutex_clocklock is available in <pthread.h>. */
-#define _GLIBCXX_USE_PTHREAD_MUTEX_CLOCKLOCK 1
+/* #undef _GLIBCXX_USE_PTHREAD_MUTEX_CLOCKLOCK */
 
@@ -1891,3 +1886,3 @@
    available in <pthread.h>. */
-#define _GLIBCXX_USE_PTHREAD_RWLOCK_CLOCKLOCK 1
+/* #undef _GLIBCXX_USE_PTHREAD_RWLOCK_CLOCKLOCK */
 
@@ -1929,3 +1924,3 @@
    into namespace std in <cuchar> for C++20. */
-#define _GLIBCXX_USE_UCHAR_C8RTOMB_MBRTOC8_CXX20 1
+/* #undef _GLIBCXX_USE_UCHAR_C8RTOMB_MBRTOC8_CXX20 */
 
@@ -1933,3 +1928,3 @@
    into namespace std in <cuchar> for -fchar8_t. */
-#define _GLIBCXX_USE_UCHAR_C8RTOMB_MBRTOC8_FCHAR8_T 1
+/* #undef _GLIBCXX_USE_UCHAR_C8RTOMB_MBRTOC8_FCHAR8_T */
```

### 2.3 Headers under `c++/13` whose text differs from Debian 13.3

- **Common headers (`c++/13`, excluding arch dir):** 58 of 791 files differ (0 added, 0 removed):
  - `array`
  - `bit`
  - `bits/atomic_futex.h`
  - `bits/basic_string.h`
  - `bits/chrono.h`
  - `bits/chrono_io.h`
  - `bits/cpp_type_traits.h`
  - `bits/deque.tcc`
  - `bits/fs_dir.h`
  - `bits/hashtable.h`
  - `bits/hashtable_policy.h`
  - `bits/iterator_concepts.h`
  - `bits/locale_facets_nonio.tcc`
  - `bits/memory_resource.h`
  - `bits/new_allocator.h`
  - `bits/ranges_algo.h`
  - `bits/ranges_algobase.h`
  - `bits/ranges_base.h`
  - `bits/ranges_uninitialized.h`
  - `bits/ranges_util.h`
  - `bits/std_abs.h`
  - `bits/stl_algobase.h`
  - `bits/stl_bvector.h`
  - `bits/stl_deque.h`
  - `bits/stl_iterator.h`
  - `bits/stl_vector.h`
  - `bits/vector.tcc`
  - `chrono`
  - `cmath`
  - `debug/helper_functions.h`
  - `debug/map.h`
  - `debug/safe_base.h`
  - `debug/unordered_map`
  - `experimental/bits/simd.h`
  - `experimental/bits/simd_builtin.h`
  - `experimental/bits/simd_fixed_size.h`
  - `experimental/bits/simd_x86.h`
  - `ext/bitmap_allocator.h`
  - `ext/malloc_allocator.h`
  - `ext/mt_allocator.h`
  - `ext/pool_allocator.h`
  - `format`
  - `forward_list`
  - `functional`
  - `list`
  - `numbers`
  - `numeric`
  - `pstl/glue_numeric_impl.h`
  - `pstl/numeric_impl.h`
  - `pstl/parallel_backend_tbb.h`
  - `ranges`
  - `span`
  - `stacktrace`
  - `stdatomic.h`
  - `tr2/dynamic_bitset`
  - `tr2/dynamic_bitset.tcc`
  - `type_traits`
  - `variant`

- **64-bit arch headers (`x86_64-redhat-linux` vs `x86_64-linux-gnu`):** 3 of 23 files differ:
  - `bits/c++config.h`
  - `bits/os_defines.h`
  - `ext/opt_random.h`
  (`bits/os_defines.h` drops the `_TIME_BITS == 64` ABI-tag block; `ext/opt_random.h` differs only in one Doxygen `@file` comment line.)
- **EL8-only multilib arch headers:** 23 files under `x86_64-redhat-linux/32/`.

## 3. Header Audit (Slip `main` `01ba21a98e00`, front-end pin `93c1f65b6392`)

Target environment: `x86_64`, `el8 glibc 2.28`, `libstdc++ 13 (toolset build 13.3.1-2.2.el8_10)`, all 113 top-level headers in `c++/13`.

### 3.1 Compile check (`-std=gnu++23` vs `-std=c++23`)

| Standard | Clang compat level | Compiled OK | Failed |
|---|---:|---:|---:|
| `-std=gnu++23` | 19 | 113 / 113 | 0 |
| `-std=gnu++23` | 22 | 113 / 113 | 0 |
| `-std=c++23` | 19 | 113 / 113 | 0 |
| `-std=c++23` | 22 | 113 / 113 | 0 |

Difference between `-std=gnu++23` and `-std=c++23`: **0 headers** (both compile check and Slip migration/verify engine gave identical outcomes on all 113 headers at both levels).

### 3.2 Standard-header migration table (`-std=gnu++23`, one moved struct per header, `--judged-control --judge-rounds 40`)

| Configuration | Verified (strict) | Verified by outcome | Total published | Refused | Published not verified |
|---|---:|---:|---:|---:|---:|
| `x86_64`, `el8 glibc 2.28`, `libstdc++ 13 (toolset)`, `-std=gnu++23`, level 19 | 64 | 7 | 71 / 113 | 42 | 0 |
| `x86_64`, `el8 glibc 2.28`, `libstdc++ 13 (toolset)`, `-std=gnu++23`, level 22 | 63 | 11 | 74 / 113 | 39 | 0 |

- **Level 19 `verified_by_outcome` (7):** `map`, `mutex`, `semaphore`, `set`, `shared_mutex`, `unordered_map`, `unordered_set`
- **Level 19 `refused` (42):** `barrier`, `bitset`, `ccomplex`, `chrono`, `codecvt`, `complex`, `complex.h`, `condition_variable`, `coroutine`, `ctgmath`, `execution`, `filesystem`, `format`, `fstream`, `functional`, `future`, `iomanip`, `ios`, `iostream`, `istream`, `iterator`, `locale`, `memory`, `memory_resource`, `ostream`, `queue`, `random`, `ranges`, `regex`, `spanstream`, `sstream`, `stacktrace`, `stdexcept`, `stop_token`, `streambuf`, `string`, `string_view`, `syncstream`, `system_error`, `tgmath.h`, `thread`, `vector`
- **Level 22 `verified_by_outcome` (11):** `bitset`, `codecvt`, `map`, `mutex`, `semaphore`, `set`, `shared_mutex`, `stdexcept`, `string`, `unordered_map`, `unordered_set`
- **Level 22 `refused` (39):** `algorithm`, `barrier`, `ccomplex`, `chrono`, `complex`, `complex.h`, `condition_variable`, `coroutine`, `ctgmath`, `execution`, `filesystem`, `format`, `fstream`, `functional`, `future`, `iomanip`, `ios`, `iostream`, `istream`, `iterator`, `locale`, `memory`, `memory_resource`, `ostream`, `queue`, `random`, `ranges`, `regex`, `spanstream`, `sstream`, `stacktrace`, `stop_token`, `streambuf`, `syncstream`, `system_error`, `tgmath.h`, `thread`, `valarray`, `vector`
- **Level 19 vs level 22 shifts (7 headers):** `bitset`, `codecvt`, `stdexcept`, `string` move `refused -> verified_by_outcome` and `string_view` moves `refused -> verified` at level 22; `algorithm` and `valarray` move `verified -> refused` at level 22 (`derived_indeterminate` on `std::ranges::borrowed_subrange_t`).
