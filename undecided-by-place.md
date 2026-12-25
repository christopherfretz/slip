# Undecided rows of the final image, by kind and by place

Label: 23 commands of the closure (21 unit tests, `lib/IR/PassTimingInfo.cpp`, `lib/IR/LegacyPassManager.cpp`), same sources, C++23, GCC 13 headers, clang level 22, a later trial build of Slip, on closure run 3's final image (846 changed files). Not the 398-reader run itself: its report keeps counts only, no places. "rows" = key x reader. Every key is equal on both sides: undecided, not changed. The report has 147 more rows, changed string literals; they are not in this table.

```
51527 undecided rows, 11421 keys, equal on both sides: 11421 keys

BY KIND: reason/kind, keys, rows, one example (place, name)
unaccounted/satisfaction           3293   21726  /usr/include/c++/13/bits/shared_ptr.h:120  bindings in the satisfaction of std::_UnboundedArray<(anonymous namespace)::DummyFileSystem::DirIterImpl>
unaccounted/alias                  2101    9715  llvm/unittests/Support/TrailingObjectsTest.cpp:100  bindings in alias (anonymous namespace)::Class2::FixedSizeStorage<double, short>
unaccounted/deduction              2665    8259  /usr/include/c++/13/tuple:1338  bindings in deduction of template <bool, typename enable_if<_TCC<_Dummy>::template __is_explicitly_constructible<B *const &, const std::default_delete
unaccounted/base_clause            2082    5631  /usr/include/c++/13/ext/aligned_buffer.h:92  bindings in the base-clause of __gnu_cxx::__aligned_buffer<(anonymous namespace)::DummyFileSystem::DirIterImpl>
unaccounted/partial_match          1069    4162  llvm/include/llvm/Support/Casting.h:503  bindings in the match of llvm::CastInfo<type-parameter-0-0, type-parameter-0-1, typename enable_if<!is_simple_type<From>::value, void>::type> for <Map
row-unresolved/satisfaction          70    1078  /usr/include/c++/13/bits/alloc_traits.h:862  bindings in the satisfaction of std::__allocator_like<char[1]>
unaccounted/default_arg             134     883  llvm/include/llvm/ADT/DenseSet.h:268  bindings in default argument 2 of llvm::DenseSet for <llvm::StringRef>
unkeyed/sentinel                      2      46  (no place)  <substitution unkeyed alias>
decltype/alias                        1      23  /usr/include/c++/13/bits/ranges_util.h:466  bindings in alias std::ranges::borrowed_subrange_t<type-parameter-0-0>
diverged/deduction                    3       3  llvm/include/llvm/Support/JSON.h:370  bindings in deduction of template <class, class, llvm::json::Value *> llvm::json::Value::Value(const type-parameter-0-0 &)<__gnu_cxx::__normal_iterato
no-account/satisfaction               1       1  /usr/include/c++/13/bits/stl_pair.h:305  bindings in the satisfaction of template <class, class> std::pair<type-parameter-0-0, type-parameter-0-1> std::<deduction guide for pair>(const type-p

BY PLACE, first 40: place, keys, rows, share of all rows, kinds
/usr/include/c++/13/ostream:801                                               240   1785   3.5 %  sum  3.5 %  max readers of one key 21  {'deduction': 1785}
/usr/include/c++/13/ostream:775                                               240   1785   3.5 %  sum  6.9 %  max readers of one key 21  {'satisfaction': 1785}
/usr/include/c++/13/type_traits:176                                           435   1426   2.8 %  sum  9.7 %  max readers of one key 23  {'base_clause': 1426}
/usr/include/c++/13/concepts:152                                              184   1390   2.7 %  sum 12.4 %  max readers of one key 23  {'satisfaction': 1390}
/usr/include/c++/13/bits/iterator_concepts.h:533                              240   1338   2.6 %  sum 15.0 %  max readers of one key 23  {'satisfaction': 692, 'partial_match': 646}
/usr/include/c++/13/bits/iterator_concepts.h:525                              240   1338   2.6 %  sum 17.6 %  max readers of one key 23  {'satisfaction': 692, 'partial_match': 646}
/usr/include/c++/13/tuple:1262                                                264   1265   2.5 %  sum 20.0 %  max readers of one key 23  {'alias': 1265}
/usr/include/c++/13/tuple:1268                                                258   1223   2.4 %  sum 22.4 %  max readers of one key 23  {'alias': 1223}
/usr/include/c++/13/tuple:1393                                                167    830   1.6 %  sum 24.0 %  max readers of one key 23  {'satisfaction': 416, 'deduction': 414}
/usr/include/c++/13/bits/chrono.h:550                                          45    720   1.4 %  sum 25.4 %  max readers of one key 23  {'default_arg': 480, 'alias': 240}
/usr/include/c++/13/format:2061                                                48    720   1.4 %  sum 26.8 %  max readers of one key 15  {'partial_match': 360, 'satisfaction': 360}
/usr/include/c++/13/type_traits:1039                                          181    647   1.3 %  sum 28.1 %  max readers of one key 23  {'alias': 647}
/usr/include/c++/13/bits/iterator_concepts.h:543                              119    646   1.3 %  sum 29.3 %  max readers of one key 23  {'alias': 646}
/usr/include/c++/13/tuple:1252                                                124    591   1.1 %  sum 30.5 %  max readers of one key 23  {'alias': 591}
/usr/include/c++/13/tuple:1245                                                124    591   1.1 %  sum 31.6 %  max readers of one key 23  {'alias': 591}
/usr/include/c++/13/bits/iterator_concepts.h:180                              108    532   1.0 %  sum 32.7 %  max readers of one key 23  {'alias': 266, 'satisfaction': 266}
/usr/include/c++/13/bits/iterator_concepts.h:135                              108    532   1.0 %  sum 33.7 %  max readers of one key 23  {'partial_match': 266, 'satisfaction': 266}
/usr/include/c++/13/bits/iterator_concepts.h:128                              108    532   1.0 %  sum 34.7 %  max readers of one key 23  {'partial_match': 266, 'satisfaction': 266}
/usr/include/c++/13/type_traits:1045                                          130    519   1.0 %  sum 35.7 %  max readers of one key 23  {'base_clause': 519}
/usr/include/c++/13/type_traits:1107                                          146    516   1.0 %  sum 36.7 %  max readers of one key 21  {'alias': 516}
/usr/include/c++/13/bits/stl_pair.h:315                                        72    477   0.9 %  sum 37.7 %  max readers of one key 23  {'satisfaction': 477}
/usr/include/c++/13/bits/stl_pair.h:323                                        72    477   0.9 %  sum 38.6 %  max readers of one key 23  {'satisfaction': 477}
/usr/include/c++/13/bits/iterator_concepts.h:109                               68    472   0.9 %  sum 39.5 %  max readers of one key 23  {'satisfaction': 472}
/usr/include/c++/13/tuple:1661                                                 99    458   0.9 %  sum 40.4 %  max readers of one key 23  {'satisfaction': 458}
/usr/include/c++/13/tuple:1377                                                 84    416   0.8 %  sum 41.2 %  max readers of one key 23  {'deduction': 416}
/usr/include/c++/13/tuple:1401                                                 84    416   0.8 %  sum 42.0 %  max readers of one key 23  {'satisfaction': 416}
/usr/include/c++/13/tuple:1384                                                 83    414   0.8 %  sum 42.8 %  max readers of one key 23  {'deduction': 414}
/usr/include/c++/13/tuple:1370                                                 83    414   0.8 %  sum 43.6 %  max readers of one key 23  {'deduction': 414}
/usr/include/c++/13/tuple:1324                                                 79    408   0.8 %  sum 44.4 %  max readers of one key 23  {'deduction': 408}
/usr/include/c++/13/type_traits:160                                           170    399   0.8 %  sum 45.2 %  max readers of one key 23  {'deduction': 399}
/usr/include/c++/13/type_traits:1416                                           78    348   0.7 %  sum 45.8 %  max readers of one key 23  {'base_clause': 348}
third-party/unittest/googletest/include/gtest/gtest-printers.h:325            178    346   0.7 %  sum 46.5 %  max readers of one key 21  {'partial_match': 346}
/usr/include/c++/13/bits/iterator_concepts.h:201                               22    326   0.6 %  sum 47.2 %  max readers of one key 23  {'partial_match': 163, 'satisfaction': 163}
/usr/include/c++/13/bits/iterator_concepts.h:297                               22    326   0.6 %  sum 47.8 %  max readers of one key 23  {'partial_match': 163, 'satisfaction': 163}
/usr/include/c++/13/concepts:148                                               40    326   0.6 %  sum 48.4 %  max readers of one key 23  {'satisfaction': 326}
/usr/include/c++/13/concepts:263                                               40    326   0.6 %  sum 49.1 %  max readers of one key 23  {'satisfaction': 326}
/usr/include/c++/13/concepts:166                                               40    326   0.6 %  sum 49.7 %  max readers of one key 23  {'satisfaction': 326}
/usr/include/c++/13/concepts:186                                               40    326   0.6 %  sum 50.3 %  max readers of one key 23  {'satisfaction': 326}
/usr/include/c++/13/bits/iterator_concepts.h:652                               40    326   0.6 %  sum 50.9 %  max readers of one key 23  {'satisfaction': 326}
/usr/include/c++/13/bits/iterator_concepts.h:660                               40    326   0.6 %  sum 51.6 %  max readers of one key 23  {'satisfaction': 326}

BY FILE, first 20
/usr/include/c++/13/bits/iterator_concepts.h                                 1865  12174  23.6 %
/usr/include/c++/13/tuple                                                    2160   8578  16.6 %
/usr/include/c++/13/type_traits                                              2334   6955  13.5 %
/usr/include/c++/13/concepts                                                  687   5423  10.5 %
/usr/include/c++/13/ostream                                                   494   3738   7.3 %
/usr/include/c++/13/bits/stl_pair.h                                           733   3120   6.1 %
/usr/include/c++/13/bits/chrono.h                                              86   1415   2.7 %
/usr/include/c++/13/bits/unique_ptr.h                                         291   1319   2.6 %
/usr/include/c++/13/format                                                     84   1260   2.4 %
/usr/include/c++/13/bits/ranges_base.h                                         63   1097   2.1 %
llvm/include/llvm/Support/YAMLTraits.h                                        724    724   1.4 %
/usr/include/c++/13/bits/stl_iterator.h                                        80    572   1.1 %
/usr/include/c++/13/compare                                                    43    539   1.0 %
third-party/unittest/googletest/include/gtest/gtest-printers.h                283    537   1.0 %
/usr/include/c++/13/string_view                                                24    470   0.9 %
third-party/unittest/googletest/include/gtest/gtest-matchers.h                 91    402   0.8 %
/usr/include/c++/13/bits/parse_numbers.h                                       24    396   0.8 %
/usr/include/c++/13/ratio                                                      21    355   0.7 %
llvm/include/llvm/Support/HashBuilder.h                                       323    323   0.6 %
third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h    91    231   0.4 %

WHERE: {'standard library': '48462 (94.1 %)', 'llvm': '1792 (3.5 %)', 'gtest': '1227 (2.4 %)', '(no place)': '46 (0.1 %)'}
places in all: 430
ROW'S NAME: {'none': '39485 (76.6 %)', 'name of the migrated project in it': '12042 (23.4 %)'}
```

## The two rows without a place (`unkeyed/sentinel`)

**What the row carries: nothing that leads to a place.** Slip writes one summed row per translation unit and kind (`alias`, `default_arg`), without an entity, a holder or a file. That is Slip's writing, not the front end's: its table of written references marks single specialisations as unkeyed, and each mark has a place, a holder and the name that was read.

The marks behind the two rows, listed with a copy of the pinned front end that also prints the mark (C++23, GCC 13 headers):

| source | `alias` marks | `default` marks | places |
|---|---|---|---|
| `#include <chrono>` alone | 34 | 38 | the first two places below, and 4 of `default` at `<format>` |
| `lib/IR/PassTimingInfo.cpp` | 33 | 24 | `bits/chrono.h` 24 and 24, `llvm/ADT/FunctionExtras.h` 9 `alias` |

`<memory>`, `<string>`, `<vector>`, `<algorithm>`, `<functional>`, `<map>`, `<ranges>`, `<tuple>`, `<optional>`, `<ostream>`: no mark.

Three examples (place of the name, name, holder):

1. `default`: `bits/chrono.h:548:44`, `num` -> `std::ratio<1, 1000000000>::num` (`ratio:273`), holder `std::chrono::duration<long double, std::ratio<1, 1000000000>>::__divide` (`bits/chrono.h:550:10`). It stands in the default argument of a member alias template: `template<..., intmax_t __gcd1 = _S_gcd(_R1::num, _R2::num), ...> using __divide = ...`. The same at `:549`.
2. `alias`: `bits/chrono.h:550:55`, `den` -> `std::ratio<1, 1000000000>::den` (`ratio:276`), the same holder. It stands in the body of that alias, `ratio<(_R1::num / __gcd1) * (_R2::den / __gcd2), ...>`. The same at `:551`.
3. `alias`: `llvm/ADT/FunctionExtras.h:71:58`, `declval` -> `std::declval<const llvm::PreservedAnalyses &>`, holder `llvm::detail::EnableIfCallable` (`:69:7`), an alias template whose body has `decltype(std::declval<CallableT>()(...))`. The same at `:74` and `:77`.

A fourth form, only in `<chrono>` through `<format>`: `default` at `format:2292:37` (`formatter_type`) and `format:2294:55` (`char_type`), default arguments of the concept `std::__format::__formattable_with`.

**So the marks of these two sources come from few places:** `__divide` in `bits/chrono.h`, `__formattable_with` in `<format>`, `EnableIfCallable` in `FunctionExtras.h`. The other 22 readers of the table were not listed one by one.

**Could Slip write single rows?** Read in the code, not built: a row per marked specialisation would add rows to the digest, about 57 for this reader, and so need a new digest scheme. Naming the first marked specialisation in the row's text, or all of them in the report, changes no digest.
