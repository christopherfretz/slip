# Names that clang and LLVM both declare

From the unmoved tree, by `declared-names.py`: what clang 19 lists as declared in `clang` and in `llvm`, without what is in unnamed namespaces. `run` = units of the run that declare it, `others` = other units and single headers.

| Name | What it is in clang | `clang::`: run | `llvm::`: run | `llvm::`: others |
|---|---|---|---|---|
| `Dependence` | **class of its own** | 873 | 0 | 14 |
| `Dependence::Dependence` | member of it | 873 | 0 | 14 |
| `Interpreter` | **class of its own** | 12 | 0 | 3 |
| `Interpreter::Interpreter` | member of it | 11 | 0 | 3 |
| `Interpreter::create` | member of it | 11 | 0 | 3 |
| `Interpreter::~Interpreter` | member of it | 11 | 0 | 3 |
| `LiveVariables` | **class of its own** | 7 | 0 | 397 |
| `LiveVariables::LiveVariables` | member of it | 7 | 0 | 9 |
| `AArch64` | namespace | 38 | 10 | 83 |
| `AMDGPU` | namespace | 38 | 21 | 44 |
| `ARM` | namespace | 38 | 18 | 163 |
| `ArrayRef` | using-declaration of LLVM's | 1190 | 1223 | 3221 |
| `BPF` | namespace | 38 | 0 | 1 |
| `Error` | using-declaration of LLVM's | 1 | 1203 | 3042 |
| `Expected` | using-declaration of LLVM's | 1190 | 1217 | 3024 |
| `Hexagon` | namespace | 38 | 0 | 11 |
| `IntrusiveRefCntPtr` | using-declaration of LLVM's | 1190 | 1197 | 902 |
| `IntrusiveRefCntPtrInfo` | using-declaration of LLVM's | 1190 | 1197 | 609 |
| `LoongArch` | namespace | 38 | 3 | 9 |
| `Mips` | namespace | 38 | 0 | 18 |
| `MutableArrayRef` | using-declaration of LLVM's | 1190 | 1217 | 3031 |
| `NVPTX` | namespace | 38 | 0 | 8 |
| `OwningArrayRef` | using-declaration of LLVM's | 1190 | 1217 | 3029 |
| `PPC` | namespace | 38 | 0 | 11 |
| `PrintTo` | functions, other parameters | 1 | 267 | 579 |
| `RISCV` | namespace | 39 | 9 | 13 |
| `RefCountedBase` | using-declaration of LLVM's | 1190 | 1197 | 609 |
| `SaveAndRestore` | using-declaration of LLVM's | 1190 | 1190 | 14 |
| `SmallString` | using-declaration of LLVM's | 1190 | 1211 | 2277 |
| `SmallVector` | using-declaration of LLVM's | 1190 | 1222 | 3205 |
| `SmallVectorImpl` | using-declaration of LLVM's | 1190 | 1224 | 3251 |
| `SrcMgr` | namespace | 713 | 0 | 73 |
| `StringRef` | using-declaration of LLVM's | 1190 | 1232 | 3337 |
| `SystemZ` | namespace | 38 | 0 | 14 |
| `T` | template parameter | 873 | 1225 | 3308 |
| `Twine` | using-declaration of LLVM's | 1190 | 1227 | 3293 |
| `VE` | namespace | 38 | 0 | 2 |
| `VersionTuple` | using-declaration of LLVM's | 1190 | 1201 | 1924 |
| `WebAssembly` | namespace | 38 | 0 | 20 |
| `X86` | namespace | 38 | 4 | 89 |
| `addHash` | functions, other parameters | 1101 | 1123 | 1626 |
| `any` | using-declaration of LLVM's | 926 | 1114 | 2069 |
| `cast` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `cast_if_present` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `cast_or_null` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `detail` | namespace | 948 | 1227 | 3317 |
| `detail::T` | template parameter | 528 | 1209 | 3063 |
| `driver` | namespace | 266 | 440 | 1 |
| `dyn_cast` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `dyn_cast_if_present` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `dyn_cast_or_null` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `hash_value` | functions, other parameters | 1159 | 1224 | 3280 |
| `hlsl` | namespace | 9 | 742 | 4 |
| `internal` | namespace | 10 | 0 | 8 |
| `isa` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `isa_and_nonnull` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `isa_and_present` | using-declaration of LLVM's | 1190 | 1202 | 2422 |
| `make_error` | using-declaration of LLVM's | 1 | 1014 | 2360 |
| `make_error_code` | functions, other parameters | 238 | 874 | 266 |
| `operator!=` | functions, other parameters | 1156 | 1224 | 3303 |
| `operator&` | functions, other parameters | 1134 | 1128 | 2460 |
| `operator&=` | functions, other parameters | 926 | 1114 | 2078 |
| `operator*` | functions, other parameters | 868 | 1094 | 2347 |
| `operator+` | functions, other parameters | 873 | 1213 | 3112 |
| `operator-` | functions, other parameters | 873 | 1094 | 2269 |
| `operator<` | functions, other parameters | 1131 | 1224 | 3234 |
| `operator<<` | functions, other parameters | 1136 | 1206 | 3114 |
| `operator<=` | functions, other parameters | 1131 | 1223 | 3207 |
| `operator==` | functions, other parameters | 1157 | 1224 | 3303 |
| `operator>` | functions, other parameters | 1131 | 1223 | 3207 |
| `operator>=` | functions, other parameters | 1131 | 1223 | 3207 |
| `operator^` | functions, other parameters | 926 | 1128 | 2459 |
| `operator^=` | functions, other parameters | 926 | 1114 | 2069 |
| `operator\|` | functions, other parameters | 1134 | 1128 | 2462 |
| `operator\|=` | functions, other parameters | 926 | 1114 | 2078 |
| `operator~` | functions, other parameters | 1134 | 1128 | 2457 |
| `raw_ostream` | using-declaration of LLVM's | 1190 | 1222 | 3162 |
| `raw_pwrite_stream` | using-declaration of LLVM's | 1190 | 1217 | 3014 |
