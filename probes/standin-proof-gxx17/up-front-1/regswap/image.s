.align	2
.p2align 4,,11
.L0:
.cfi_startproc
mov	x12, 5728
sub	sp, sp, x12
.cfi_def_cfa_offset 5728
add	x8, sp, 160
mov	w4, 1
mov	x3, 0
mov	x1, 93
stp	x29, x30, [sp, 16]
.cfi_offset 29, -5712
.cfi_offset 30, -5704
add	x29, sp, 16
stp	x19, x20, [sp, 32]
stp	x25, x26, [sp, 80]
.cfi_offset 19, -5696
.cfi_offset 20, -5688
.cfi_offset 25, -5648
.cfi_offset 26, -5640
adrp	x26, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
add	x19, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
mov	x2, x19
stp	x21, x22, [sp, 48]
.cfi_offset 21, -5680
.cfi_offset 22, -5672
mov	x21, x0
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "#define MACRO_IN_INCLUDE 0\n#define MACRO_DEFINED\n#undef MACRO_DEFINED\n#undef MACRO_UNDEFINED\n">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "#define MACRO_IN_INCLUDE 0\n#define MACRO_DEFINED\n#undef MACRO_DEFINED\n#undef MACRO_UNDEFINED\n">
stp	x23, x24, [sp, 64]
add	x22, x21, 2168
stp	x27, x28, [sp, 96]
.cfi_offset 23, -5664
.cfi_offset 24, -5656
.cfi_offset 27, -5632
.cfi_offset 28, -5624
bl	_ZN4llvm12MemoryBuffer12getMemBufferENS_9StringRefES1_b
mov	x2, x19
add	x8, sp, 168
mov	w4, 1
mov	x3, 0
mov	x1, 107
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "#define M(x) x\n#define INC \"/test-header.h\"\n#include M(INC)\n#define INC2 </test-header.h>\n#include M(INC2)\n">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "#define M(x) x\n#define INC \"/test-header.h\"\n#include M(INC)\n#define INC2 </test-header.h>\n#include M(INC2)\n">
bl	_ZN4llvm12MemoryBuffer12getMemBufferENS_9StringRefES1_b
add	x19, sp, 2464
ldr	x6, [sp, 168]
mov	x0, x22
mov	x1, x19
mov	w5, 0
mov	w4, 0
mov	w3, 0
mov	w2, 0
str	xzr, [sp, 168]
str	x6, [sp, 2464]
bl	_ZN4llvm13SourceManager12createFileIDESt10unique_ptrINS_12MemoryBufferESt14default_deleteIS2_EENS_6SrcMgr18CharacteristicKindEijNS_14SourceLocationE
str	w0, [x21, 2616]
ldr	x0, [sp, 2464]
cbz	x0, .L1
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
.L1:
ldr	x5, [sp, 160]
mov	x4, 0
mov	x2, 14
add	x0, x21, 48
adrp	x1, <.rodata._ZN12_GLOBAL__N_140SourceManagerTest_locationPrintTest_Test8TestBodyEv.str1,"aMS",@progbits ; .string "/test-header.h">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_140SourceManagerTest_locationPrintTest_Test8TestBodyEv.str1,"aMS",@progbits ; .string "/test-header.h">
ldp	x3, x5, [x5, 8]
sub	x3, x5, x3
bl	_ZN4llvm11FileManager17getVirtualFileRefENS_9StringRefEll
ldr	x3, [sp, 160]
mov	x1, x0
mov	x2, x19
mov	x0, x22
str	xzr, [sp, 160]
str	x3, [sp, 2464]
bl	_ZN4llvm13SourceManager20overrideFileContentsENS_12FileEntryRefESt10unique_ptrINS_12MemoryBufferESt14default_deleteIS3_EE
ldr	x0, [sp, 2464]
cbz	x0, .L2
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
.L2:
adrp	x24, :got:_ZTVN4llvm19TrivialModuleLoaderE
ldr	x24, [x24, :got_lo12:_ZTVN4llvm19TrivialModuleLoaderE]
add	x23, sp, 304
mov	x2, x23
mov	x1, x19
add	x3, x24, 16
add	x0, sp, 2472
str	x3, [sp, 192]
add	x20, x21, 864
strh	wzr, [sp, 200]
add	x25, x21, 2864
str	xzr, [sp, 2464]
bl	_ZNSt14__shared_countILN9__gnu_cxx12_Lock_policyE2EEC1IN4llvm19HeaderSearchOptionsESaIvEJEEERPT_St20_Sp_alloc_shared_tagIT0_EDpOT1_
ldr	x5, [x21, 3696]
mov	x0, x23
mov	x3, x20
mov	x4, x25
mov	x2, x22
mov	x1, x19
bl	_ZN4llvm12HeaderSearchC1ESt10shared_ptrINS_19HeaderSearchOptionsEERNS_13SourceManagerERNS_17DiagnosticsEngineERKNS_11LangOptionsEPKNS_10TargetInfoE
ldr	x0, [sp, 2472]
cbz	x0, .L3
bl	_ZNSt16_Sp_counted_baseILN9__gnu_cxx12_Lock_policyE2EE10_M_releaseEv
.L3:
mov	x0, 392
str	xzr, [sp, 272]
bl	_Znwm
mov	x8, x0
movi	v0.4s, 0
mov	x1, x8
movi	v1.2s, 0x1
mov	x10, x8
adrp	x0, :got:_ZTVSt23_Sp_counted_ptr_inplaceIN4llvm19PreprocessorOptionsESaIvELN9__gnu_cxx12_Lock_policyE2EE
ldr	x0, [x0, :got_lo12:_ZTVSt23_Sp_counted_ptr_inplaceIN4llvm19PreprocessorOptionsESaIvELN9__gnu_cxx12_Lock_policyE2EE]
add	x4, x8, 112
stp	q0, q0, [x8, 16]
mov	w5, 257
add	x0, x0, 16
str	x0, [x8]
add	x0, x8, 144
str	d1, [x8, 8]
add	x7, x8, 200
str	q0, [x8, 48]
mov	w13, 16777472
mov	w12, 1
str	q0, [x1, 64]!
add	x9, x8, 16
mov	x2, x20
str	xzr, [x1, 16]
add	x27, sp, 192
str	w5, [x8, 88]
add	x20, sp, 272
strh	wzr, [x8, 92]
mov	x3, x25
stp	x4, xzr, [x8, 96]
mov	x6, x27
mov	x1, x20
strb	wzr, [x8, 112]
mov	x5, x23
stp	x0, xzr, [x8, 128]
mov	x4, x22
mov	x0, x19
strb	wzr, [x8, 144]
str	q0, [x10, 160]!
str	xzr, [x10, 16]
str	wzr, [x8, 184]
strh	wzr, [x8, 188]
strb	wzr, [x8, 190]
str	wzr, [x8, 200]
str	xzr, [x8, 208]
stp	x7, x7, [x7, 16]
str	xzr, [x7, 32]
mov	x7, 0
str	wzr, [x8, 240]
strb	wzr, [x8, 244]
str	w13, [x8, 248]
strb	w12, [x8, 252]
stp	q0, q0, [x8, 256]
stp	q0, q0, [x8, 288]
str	xzr, [x8, 320]
strh	wzr, [x8, 328]
str	wzr, [x8, 332]
strb	wzr, [sp]
str	wzr, [sp, 8]
stp	xzr, xzr, [x8, 336]
stp	xzr, xzr, [x8, 352]
strh	wzr, [x8, 368]
strb	wzr, [x8, 384]
stp	x9, x8, [sp, 272]
bl	_ZN4llvm12PreprocessorC1ESt10shared_ptrINS_19PreprocessorOptionsEERNS_17DiagnosticsEngineERKNS_11LangOptionsERNS_13SourceManagerERNS_12HeaderSearchERNS_12ModuleLoaderEPNS_20IdentifierInfoLookupEbNS_19TranslationUnitKindE
ldr	x0, [sp, 280]
cbz	x0, .L4
bl	_ZNSt16_Sp_counted_baseILN9__gnu_cxx12_Lock_policyE2EE10_M_releaseEv
.L4:
ldr	x1, [x21, 3696]
mov	x2, 0
mov	x0, x19
bl	_ZN4llvm12Preprocessor10InitializeERKNS_10TargetInfoEPS2_
stp	xzr, xzr, [sp, 224]
mov	x0, 16
str	xzr, [sp, 240]
bl	_Znwm
mov	x21, x0
adrp	x1, _ZTVN12_GLOBAL__N_112_GLOBAL__N_112MacroTrackerE+16
ldr	x2, [sp, 3640]
add	x1, x1, :lo12:_ZTVN12_GLOBAL__N_112_GLOBAL__N_112MacroTrackerE+16
add	x0, sp, 224
stp	x1, x0, [x21]
cbz	x2, .L5
mov	x0, 24
bl	_Znwm
adrp	x1, :got:_ZTVN4llvm18PPChainedCallbacksE
ldr	x1, [x1, :got_lo12:_ZTVN4llvm18PPChainedCallbacksE]
ldr	x2, [sp, 3640]
add	x1, x1, 16
stp	x1, x21, [x0]
mov	x21, x0
str	x2, [x0, 16]
.L5:
mov	x0, x19
str	x21, [sp, 3640]
bl	_ZN4llvm12Preprocessor19EnterMainSourceFileEv
stp	xzr, xzr, [sp, 248]
add	x0, sp, 248
mov	x1, x0
str	x0, [sp, 120]
mov	x0, x19
str	xzr, [sp, 264]
bl	_ZN4llvm12Preprocessor17LexTokensUntilEOFEPSt6vectorINS_5TokenESaIS2_EE
mov	x28, -6148914691236517206
ldp	x0, x4, [sp, 248]
movk	x28, 0xaaab, lsl 0
add	x25, sp, 208
add	x21, sp, 184
mov	x3, x25
mov	x2, x21
mov	x8, x20
adrp	x1, <.rodata._ZN12_GLOBAL__N_150SourceManagerTest_getMacroArgExpandedLocation_Test8TestBodyEv.str1,"aMS",@progbits ; .string "toks.size()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_150SourceManagerTest_getMacroArgExpandedLocation_Test8TestBodyEv.str1,"aMS",@progbits ; .string "toks.size()">
str	wzr, [sp, 184]
sub	x4, x4, x0
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "0U">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "0U">
asr	x4, x4, 3
mul	x4, x4, x28
str	x4, [sp, 208]
bl	_ZN7testing8internal11CmpHelperEQIjmEENS_15AssertionResultEPKcS4_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L6
add	x0, x20, 8
str	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldp	x0, x4, [sp, 224]
mov	w5, 15
mov	x8, x20
mov	x3, x25
mov	x2, x21
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros.size()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros.size()">
str	w5, [sp, 184]
sub	x4, x4, x0
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "15U">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "15U">
asr	x4, x4, 4
mul	x4, x4, x28
str	x4, [sp, 208]
bl	_ZN7testing8internal11CmpHelperEQIjmEENS_15AssertionResultEPKcS4_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L7
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 40]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L8
add	x28, x25, 8
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "M">
mov	x8, x20
add	x2, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "M">
add	x3, x3, 8
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"M\"">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[0].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"M\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[0].Name">
stp	x2, x0, [sp, 128]
bl	_ZN7testing8internal11CmpHelperEQIA2_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L9
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 88]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L10
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "INC">
mov	x8, x20
add	x2, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "INC">
add	x3, x3, 56
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"INC\"">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[1].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"INC\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[1].Name">
stp	x2, x0, [sp, 144]
bl	_ZN7testing8internal11CmpHelperEQIA4_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L11
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 136]
str	xzr, [sp, 216]
and	w0, w0, 1
eor	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L12
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldp	x2, x0, [sp, 128]
mov	x8, x20
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[2].Name">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[2].Name">
add	x3, x3, 104
bl	_ZN7testing8internal11CmpHelperEQIA2_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L13
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldrb	w0, [x0, 184]
str	xzr, [sp, 216]
ands	w0, w0, 7
cset	w0, eq
strb	w0, [sp, 208]
bne	.L14
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldp	x2, x0, [sp, 144]
mov	x8, x20
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[3].Name">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[3].Name">
add	x3, x3, 152
bl	_ZN7testing8internal11CmpHelperEQIA4_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L15
add	x0, x20, 8
str	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 232]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L16
add	x28, x25, 8
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_IN_INCLUDE">
mov	x8, x20
add	x2, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_IN_INCLUDE">
add	x3, x3, 200
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[4].Name">
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_IN_INCLUDE\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[4].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_IN_INCLUDE\"">
bl	_ZN7testing8internal11CmpHelperEQIA17_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L17
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 280]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L18
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 280]
str	xzr, [sp, 216]
ands	w0, w0, 2
cset	w1, eq
strb	w1, [sp, 208]
cbnz	w0, .L19
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_DEFINED">
mov	x8, x20
add	x2, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_DEFINED">
add	x3, x3, 248
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_DEFINED\"">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[5].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_DEFINED\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[5].Name">
stp	x2, x0, [sp, 128]
bl	_ZN7testing8internal11CmpHelperEQIA14_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L20
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 328]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L21
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 328]
str	xzr, [sp, 216]
ubfx	w1, w0, 1, 1
strb	w1, [sp, 208]
tbz	x0, 1, .L22
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldp	x2, x0, [sp, 128]
mov	x8, x20
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[6].Name">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[6].Name">
add	x3, x3, 296
bl	_ZN7testing8internal11CmpHelperEQIA14_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L23
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 376]
str	xzr, [sp, 216]
and	w0, w0, 1
eor	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L24
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 376]
str	xzr, [sp, 216]
ubfx	w1, w0, 1, 1
strb	w1, [sp, 208]
tbz	x0, 1, .L25
add	x28, x25, 8
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
mov	x8, x20
adrp	x2, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_UNDEFINED">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[7].Name">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_UNDEFINED">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[7].Name">
add	x3, x3, 344
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_UNDEFINED\"">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_UNDEFINED\"">
bl	_ZN7testing8internal11CmpHelperEQIA16_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L26
add	x0, x20, 8
str	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 424]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L27
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "INC2">
mov	x8, x20
add	x2, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "INC2">
add	x3, x3, 392
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"INC2\"">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[8].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"INC2\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[8].Name">
stp	x2, x0, [sp, 128]
bl	_ZN7testing8internal11CmpHelperEQIA5_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L28
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 472]
str	xzr, [sp, 216]
and	w0, w0, 1
eor	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L29
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "M">
mov	x8, x20
add	x2, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "M">
add	x3, x3, 440
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"M\"">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[9].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"M\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[9].Name">
bl	_ZN7testing8internal11CmpHelperEQIA2_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L30
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldrb	w0, [x0, 520]
str	xzr, [sp, 216]
ands	w0, w0, 7
cset	w0, eq
strb	w0, [sp, 208]
bne	.L31
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldp	x2, x0, [sp, 128]
mov	x8, x20
ldr	x3, [sp, 224]
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[10].Name">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[10].Name">
add	x3, x3, 488
bl	_ZN7testing8internal11CmpHelperEQIA5_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L32
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 224]
ldr	x0, [x0, 568]
str	xzr, [sp, 216]
and	w0, w0, 1
strb	w0, [sp, 208]
cbz	w0, .L33
mov	x0, x28
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x3, [sp, 224]
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_IN_INCLUDE">
mov	x8, x20
add	x2, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "MACRO_IN_INCLUDE">
add	x3, x3, 536
adrp	x0, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_IN_INCLUDE\"">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[11].Name">
add	x0, x0, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "\"MACRO_IN_INCLUDE\"">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[11].Name">
bl	_ZN7testing8internal11CmpHelperEQIA17_cNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEEENS_15AssertionResultEPKcSB_RKT_RKT0_
ldrb	w0, [sp, 272]
tbz	x0, 0, .L34
ldr	x0, [sp, 112]
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x2, [sp, 224]
mov	x0, x22
ldr	w1, [x2, 144]
ldr	w2, [x2, 192]
bl	_ZNK4llvm13SourceManager25isBeforeInTranslationUnitENS_14SourceLocationES1_
strb	w0, [sp, 208]
str	xzr, [sp, 216]
tbz	x0, 0, .L35
.L36:
add	x0, x25, 8
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x2, [sp, 224]
mov	x0, x22
ldr	w1, [x2, 480]
ldr	w2, [x2, 528]
bl	_ZNK4llvm13SourceManager25isBeforeInTranslationUnitENS_14SourceLocationES1_
strb	w0, [sp, 208]
str	xzr, [sp, 216]
tbz	x0, 0, .L37
.L38:
add	x0, x25, 8
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
ldr	x0, [sp, 120]
bl	_ZNSt6vectorIN4llvm5TokenESaIS1_EED1Ev
ldp	x20, x21, [sp, 224]
.L39:
add	x1, x20, 24
cmp	x21, x20
beq	.L40
ldr	x0, [x20, 8]
cmp	x0, x1
beq	.L41
ldr	x1, [x20, 24]
add	x1, x1, 1
bl	_ZdlPvm
.L41:
add	x20, x20, 48
b	.L39
.L7:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L42
ldr	x4, [x0]
.L42:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 619
.L43:
add	x2, x2, :lo12:<.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	x0, x21
mov	w1, 2
bl	_ZN7testing8internal12AssertHelperC1ENS_14TestPartResult4TypeEPKciS5_
mov	x1, x25
mov	x0, x21
bl	_ZNK7testing8internal12AssertHelperaSERKNS_7MessageE
mov	x0, x21
bl	_ZN7testing8internal12AssertHelperD1Ev
ldr	x0, [sp, 208]
cbz	x0, .L44
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
.L44:
add	x0, x20, 8
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
.L45:
ldr	x0, [sp, 248]
cbz	x0, .L46
ldr	x1, [sp, 264]
sub	x1, x1, x0
bl	_ZdlPvm
.L46:
ldp	x20, x21, [sp, 224]
cmp	x20, x21
beq	.L47
.L48:
ldr	x0, [x20, 8]
add	x1, x20, 24
cmp	x0, x1
beq	.L49
ldr	x1, [x20, 24]
add	x1, x1, 1
bl	_ZdlPvm
.L49:
add	x20, x20, 48
cmp	x21, x20
bne	.L48
ldr	x21, [sp, 224]
.L47:
cbz	x21, .L50
ldr	x1, [sp, 240]
mov	x0, x21
sub	x1, x1, x21
bl	_ZdlPvm
.L50:
mov	x0, x19
bl	_ZN4llvm12PreprocessorD1Ev
mov	x0, x23
bl	_ZN4llvm12HeaderSearchD1Ev
mov	x0, x27
add	x24, x24, 16
str	x24, [sp, 192]
bl	_ZN4llvm12ModuleLoaderD2Ev
ldr	x0, [sp, 168]
cbz	x0, .L51
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
.L51:
ldr	x0, [sp, 160]
str	xzr, [sp, 168]
cbz	x0, .L52
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
.L52:
ldp	x29, x30, [sp, 16]
mov	x12, 5728
ldp	x19, x20, [sp, 32]
ldp	x21, x22, [sp, 48]
ldp	x23, x24, [sp, 64]
ldp	x25, x26, [sp, 80]
ldp	x27, x28, [sp, 96]
add	sp, sp, x12
.cfi_remember_state
.cfi_restore 29
.cfi_restore 30
.cfi_restore 27
.cfi_restore 28
.cfi_restore 25
.cfi_restore 26
.cfi_restore 23
.cfi_restore 24
.cfi_restore 21
.cfi_restore 22
.cfi_restore 19
.cfi_restore 20
.cfi_def_cfa_offset 0
ret
.L6:
.cfi_restore_state
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L53
ldr	x4, [x0]
.L53:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 617
b	.L43
.L9:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L54
ldr	x4, [x0]
.L54:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 622
b	.L43
.L8:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[0].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[0].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
add	x22, sp, 176
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 621
.L55:
add	x2, x2, :lo12:<.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w1, 2
bl	_ZN7testing8internal12AssertHelperC1ENS_14TestPartResult4TypeEPKciS5_
mov	x1, x21
mov	x0, x22
bl	_ZNK7testing8internal12AssertHelperaSERKNS_7MessageE
mov	x0, x22
bl	_ZN7testing8internal12AssertHelperD1Ev
mov	x0, x20
bl	_ZNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEE10_M_disposeEv
ldr	x0, [sp, 184]
cbz	x0, .L56
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
.L56:
add	x0, x25, 8
bl	_ZNSt10unique_ptrINSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEESt14default_deleteIS5_EED1Ev
b	.L45
.L10:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[1].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[1].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 624
b	.L55
.L12:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[2].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[2].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 627
b	.L55
.L11:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L57
ldr	x4, [x0]
.L57:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 625
b	.L43
.L13:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L58
ldr	x4, [x0]
.L58:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 628
b	.L43
.L14:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[3].isExpansion()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[3].isExpansion()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 630
b	.L55
.L15:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L59
ldr	x4, [x0]
.L59:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 631
b	.L43
.L16:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[4].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[4].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 633
b	.L55
.L17:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
cbz	x0, .L60
ldr	x4, [x0]
.L60:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 634
b	.L43
.L18:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[5].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[5].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 636
b	.L55
.L19:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[5].isUnDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[5].isUnDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 637
b	.L55
.L20:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L61
ldr	x4, [x0]
.L62:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 638
b	.L43
.L21:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[6].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[6].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 640
b	.L55
.L40:
ldr	x0, [sp, 224]
cbz	x0, .L50
ldr	x1, [sp, 240]
sub	x1, x1, x0
bl	_ZdlPvm
b	.L50
.L37:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x8, x20
mov	x0, x25
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "SourceMgr.isBeforeInTranslationUnit(Macros[10].Loc, Macros[11].Loc)">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "SourceMgr.isBeforeInTranslationUnit(Macros[10].Loc, Macros[11].Loc)">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
add	x22, sp, 176
ldr	x4, [sp, 272]
mov	w3, 666
mov	x0, x22
mov	w1, 1
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
add	x2, x2, :lo12:<.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
bl	_ZN7testing8internal12AssertHelperC1ENS_14TestPartResult4TypeEPKciS5_
mov	x1, x21
mov	x0, x22
bl	_ZNK7testing8internal12AssertHelperaSERKNS_7MessageE
mov	x0, x22
bl	_ZN7testing8internal12AssertHelperD1Ev
mov	x0, x20
bl	_ZNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEE10_M_disposeEv
ldr	x0, [sp, 184]
cbz	x0, .L38
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
b	.L38
.L35:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x8, x20
mov	x0, x25
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "SourceMgr.isBeforeInTranslationUnit(Macros[3].Loc, Macros[4].Loc)">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "SourceMgr.isBeforeInTranslationUnit(Macros[3].Loc, Macros[4].Loc)">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
add	x26, sp, 176
ldr	x4, [sp, 272]
mov	w3, 662
mov	x0, x26
mov	w1, 1
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
add	x2, x2, :lo12:<.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
bl	_ZN7testing8internal12AssertHelperC1ENS_14TestPartResult4TypeEPKciS5_
mov	x1, x21
mov	x0, x26
bl	_ZNK7testing8internal12AssertHelperaSERKNS_7MessageE
mov	x0, x26
bl	_ZN7testing8internal12AssertHelperD1Ev
mov	x0, x20
bl	_ZNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEE10_M_disposeEv
ldr	x0, [sp, 184]
cbz	x0, .L36
ldr	x1, [x0]
ldr	x1, [x1, 8]
blr	x1
b	.L36
.L34:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L63
ldr	x4, [x0]
.L64:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 658
b	.L43
.L33:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[11].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[11].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 657
b	.L55
.L63:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L64
.L32:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L65
ldr	x4, [x0]
.L66:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 655
b	.L43
.L31:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[10].isExpansion()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[10].isExpansion()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 654
b	.L55
.L65:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L66
.L30:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L67
ldr	x4, [x0]
.L68:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 652
b	.L43
.L29:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[9].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[9].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 651
b	.L55
.L67:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L68
.L28:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L69
ldr	x4, [x0]
.L70:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 649
b	.L43
.L27:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[8].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[8].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 648
b	.L55
.L69:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L70
.L26:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L71
ldr	x4, [x0]
.L72:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 646
b	.L43
.L25:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[7].isUnDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[7].isUnDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 645
b	.L55
.L71:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L72
.L24:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[7].isDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[7].isDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 644
b	.L55
.L23:
mov	x0, x25
bl	_ZN7testing7MessageC1Ev
ldr	x0, [sp, 280]
cbz	x0, .L73
ldr	x4, [x0]
.L74:
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 642
b	.L43
.L22:
mov	x0, x21
bl	_ZN7testing7MessageC1Ev
mov	x0, x25
mov	x8, x20
add	x22, sp, 176
adrp	x3, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
adrp	x2, <.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
add	x3, x3, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "true">
add	x2, x2, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "false">
adrp	x1, <.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[6].isUnDefinition()">
add	x1, x1, :lo12:<.rodata._ZN12_GLOBAL__N_166SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test8TestBodyEv.str1,"aMS",@progbits ; .string "Macros[6].isUnDefinition()">
bl	_ZN7testing8internal30GetBoolAssertionFailureMessageB5cxx11ERKNS_15AssertionResultEPKcS5_S5_
ldr	x4, [sp, 272]
mov	x0, x22
adrp	x2, <.rodata._ZN7testing8internal16SuiteApiResolverIN12_GLOBAL__N_117SourceManagerTestEE19GetSetUpCaseOrSuiteEPKci.part.0.constprop.0.str1,"aMS",@progbits ; .string "src/clang/unittests/Basic/SourceManagerTest.cpp">
mov	w3, 641
b	.L55
.L61:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L62
.L73:
add	x4, x26, :lo12:<.rodata._ZN12_GLOBAL__N_133SourceManagerTest_isMainFile_Test8TestBodyEv.str1,"aMS",@progbits ; .string "">
b	.L74
.cfi_endproc
.L75: