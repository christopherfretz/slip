errors stored: 40, of 1 images

| First error | Images | No error stored but those that say `clang` is gone | Also a kept directive |
|---|---|---|---|
| a kept directive | 0 | 0 | 0 |
| the macro place | 0 | 0 | 0 |
| another | 1 | 0 | 0 |

## Every item of a kind that has at most 20 items

| Kind | Images | Place | Text |
|---|---|---|---|
| `denotes_other` | 1 | `src/clang/unittests/AST/Interp/toAPValue.cpp:69` | the name of clang::interp::APSInt is bound to llvm::APSInt |
| `denotes_other` | 1 | `src/clang/unittests/AST/Interp/toAPValue.cpp:85` | the name of clang::interp::APSInt is bound to llvm::APSInt |
| `denotes_other` | 1 | `src/clang/unittests/AST/Interp/toAPValue.cpp:141` | the name of clang::interp::APSInt is bound to llvm::APSInt |
| `denotes_other` | 1 | `src/clang/unittests/AST/Interp/toAPValue.cpp:186` | the name of clang::interp::APSInt is bound to llvm::APSInt |
| `DerivedIndeterminate` | 1 | `/usr/include/c++/13/bits/shared_ptr_base.h:1742` | DerivedIndeterminate: bindings in alias std::__shared_ptr<clang::GlobalCodeCompletionAllocator, __gnu_cxx::_S_atomic>::__esft_base_t<clang::GlobalCodeCompletionAllocator> |
| `DerivedIndeterminate` | 1 | `/usr/include/c++/13/optional:1204` | DerivedIndeterminate: bindings in alias std::__optional_eq_t<llvm::MemoryBufferRef, std::nullopt_t> |
| `DerivedIndeterminate` | 1 | `/usr/include/c++/13/optional:1209` | DerivedIndeterminate: bindings in alias std::__optional_ne_t<llvm::MemoryBufferRef, std::nullopt_t> |
| `DerivedChanged` | 1 | `src/clang/include/clang/Sema/ParsedAttr.h:1128` | DerivedChanged: bindings in deduction of template <class, typename enable_if<std::is_same<ACI, AttributeCommonInfo>::value, int>::type> const llvm::StreamingDiagnostic & llvm::operator<<(const llvm::S |
| `DerivedChanged` | 1 | `src/clang/include/clang/Sema/ParsedAttr.h:1138` | DerivedChanged: bindings in deduction of template <class, typename enable_if<std::is_same<ACI, AttributeCommonInfo>::value, int>::type> const llvm::StreamingDiagnostic & llvm::operator<<(const llvm::S |
| `DerivedChanged` | 1 | `src/llvm/include/llvm/ADT/STLExtras.h:410` | DerivedChanged: bindings in alias llvm::detail::check_has_free_function_rbegin<llvm::iterator_range<clang::Stmt **>> |
| `DerivedIndeterminate` | 1 | `src/llvm/include/llvm/Support/HashBuilder.h:208` | DerivedIndeterminate: bindings in alias llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<llvm::APSInt> |
| `DerivedChanged` | 1 | `src/llvm/include/llvm/Support/raw_ostream.h:426` | DerivedChanged: bindings in deduction of template <class, class> typename enable_if<!std::is_reference_v<OStream> && std::is_base_of_v<raw_ostream, OStream>, type-parameter-0-0 &&>::type llvm::operato |
| `DerivedIndeterminate` | 1 | `src/third-party/unittest/googletest/include/gtest/gtest-printers.h:233` | DerivedIndeterminate: bindings in deduction of template <class, class> decltype((void)(*os << ::llvm_gtest::printable(value))) testing::internal::internal_stream_operator_without_lexical_name_lookup:: |
| `DerivedIndeterminate` | 1 | `src/third-party/unittest/googletest/include/gtest/gtest-printers.h:325` | DerivedIndeterminate: bindings in the match of testing::internal::FindFirstPrinter<type-parameter-0-0, decltype(Printer::PrintValue(std::declval<const T &>(), nullptr)), type-parameter-0-1, type-param |
| `DerivedIndeterminate` | 1 | `src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` | DerivedIndeterminate: bindings in the match of llvm_gtest::StreamSwitch<type-parameter-0-0, decltype((void)(std::declval<llvm::raw_ostream &>() << ConvertibleTo<const T &>()))> for <char[12], void> |
| `no_verdict` | 1 | `src/clang/lib/Driver/ToolChains/Gnu.cpp:None` | no_verdict: pre-image: its digests are not those of the map shard (first: declared src/clang/lib/Driver/ToolChains/Gnu.h; 1 differ) |
| `no_verdict` | 1 | `src/clang/lib/Sema/ParsedAttr.cpp:None` | no_verdict: pre-image: its digests are not those of the map shard (first: derived build/tools/clang/include/clang/Sema/AttrParsedAttrImpl.inc; 1 differ) |
| `ownership_merge` | 0 | `src/clang/include/clang/Analysis/CallGraph.h:42` | ownership_merge |

## Readers by folder of clang

| Folder | Accepted | Not parsed |
|---|---|---|
| `lib` | 904 | 0 |
| `unittests` | 265 | 1 |
| `tools` | 63 | 0 |
| `examples` | 6 | 0 |
| `clang` | 3 | 0 |
