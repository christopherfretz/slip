# R2 exposure outside scheduled work

Use Slip `2630edacf` with Kiln `1a732aeca`, Clang 19, C++20,
one compile command per source and the source directory owned.
Migrate `legacy` to `acme` under the closed-world premise. Use
`held.policy` for position, state and argument, `yaml.policy` for
qualified, and no policy for trait.

| Repro | lib/Support | SupportTests | What the control shows |
| --- | ---: | ---: | --- |
| position.cc, state.cc | 45 | 302 | File-text-only image lookup. Each reduced case goes from 0/3 to 2/3 on WP-456 and verifies strictly. |
| argument.cc | 2 | 67 | Macro-involved image lookup. The first refusal is an argument of IDENT, with a second file reference later. |
| trait.cc | 11 | 31 | A registration macro opens the root and declares a specialization. Two macro-body pins, one mover. |
| qualified.cc | 20 | 4 | Qualified member of a class template specialization. Two declarator placement pins and one mover, including with WP-454. |

The first two rows partition the pure image-lookup cases, 47 and
369. Argument-only accounts for 1 and 34. Mixed file and macro witnesses
account for 1 and 33. The macro rows include the previously investigated
Path.cpp cases. Their totals do not predict recovery by any one change.
The 45 and 302 include refusal causes outside WP-456. Older query
traces with both matching observer and matching range put the narrower
PositionBuiltin or MacroStateDiffers subset at 24 and 177.

In trait.cc the opening vote says `rename_projection`. The reducer
already receives the use fates. The remaining Slip decision is whether
a common replacement at the definition can cover every root use with
its required placement and projection evidence. A definition-only
edit is unsafe if any use is stringized, pasted, read-only or staying.

## Accounting

Use the final owned stayers from `probes/218-r2-slice-store` (e351f104d)
and `probes/218-r2-support-store` (aaa5981f5). Follow the recorded
parents to pin roots, counting each stayer once. Exclude the 55 F2
losses on SupportTests. Exclude any chain with S4 or ordinary lookup
for the new groups, and require all remaining roots to have the named
cause. Split the image group by the macro flags of all matching sites.
Attribute YAML registrations only where YAMLTraits.h is a witness.
Treat the explicit template remainder separately from plain WP-454
declarators. No unexplained directive or placement refusal is credited
as a known fix.

Before WP-456, 1,153 lib stayers touch the S4 or ordinary route,
including 49 truncated chains. The relative declarator, bitmask and
unnamed anchor families add 66 outside those routes. The complete-path
union is 1,170 of 1,347 (86.9%). Including the 49 gives 1,219 (90.5%).
Moving 90% of 2,837 requires 2,554 movers, 1,064 above R2's 1,490.
These counts describe exposure. Only a judged run can establish lift.
