# WP-449 SupportTests Verify readback

Candidate `e68673653` on Kiln `4ec98fc9e`, evidence `0ae84a0d5`.
The TSV joins `summary.units`, `verify-report.not_verified`, and
`verify-report.migration_verdicts` by observer. It contains edited units
with an unverified verdict and no final recorded planner refusal.

All 115 indeterminate units parsed and mapped. Each has only
`derived_indeterminate` digest findings and the per-observer reason
`mismatch`. They account for 59,183 indeterminate observer findings. In the
grouped Verify report, `type_traits` and `tuple` account for 3,918 and 3,266
of the groups whose first observer is in this cohort. The largest unit
counts are FormatVariadicTest (1,934), YAMLIOTest (1,608) and ThreadPool
(1,565). The placement refusals primarily explain the mover collapse.
These indeterminate statuses come from Verify's digest outcome after planning.

On the published D-1 R3 SupportTests head (`d62df7c1d` on Kiln
`1a397ef62`), the same 115 paths were unverified with a final
`spell_rejected` planner refusal, which xtask classifies as refused.
103 had only indeterminate digest findings there. On R3's pre-D-1 control,
106 of these paths had only indeterminate digest findings. The comparison
identifies the reporting change, while individual digest findings can
change with the edit set and pin.

The other three rows have determinate findings. JSONTest has five derived
changes around `llvm::json::Value` deduction and standard-library traits.
Signals has a removed and added using-directive at line 41. The raw socket
stream test has one deduction change for `llvm::operator<<` at
`raw_ostream.h:426`.
