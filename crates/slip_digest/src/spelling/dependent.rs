//! WP-536. The two parses have different table ids. Keep only mapped keys
//! and the correspondence from the overlay between their lifetimes.
use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::kiln::ast::written_refs::REF_UNRESOLVED;

use super::{
    Check, Digest, Input, MarkableEdit, Placed, ReadOnly, Role, RuleTable, Spelling, Unit,
    WalkInputs, WrittenRefId, place_names,
};

/// The post-image evidence for the dependent spelling checks of one observer.
/// Only the matching pre-image can turn a provisional answer into a hold.
#[derive(Debug, Default)]
pub struct DependentChecks {
    sites: Vec<Site>,
}

#[derive(Debug)]
struct Site {
    index: usize,
    edit: MarkableEdit,
    // Unit order distinguishes expansions that share the same body bytes.
    post: Vec<Lookup>,
}

#[derive(Debug)]
struct Lookup {
    role: Role,
    declarations: BTreeSet<Digest>,
    adl: bool,
    selected: BTreeMap<Digest, Digest>,
}

fn failed(cause: &str) -> Spelling {
    Spelling::Fails { found: None, found_name: format!("<dependent spelling: {cause}>") }
}

impl Check<'_, '_> {
    fn lookup(&mut self, id: WrittenRefId) -> Result<Lookup, &'static str> {
        let ast = self.input.ast;
        let refs = &ast.written_refs;
        let row = refs.get(id);
        let set = refs.found_at_definition(id).ok_or("missing definition-time found set")?;
        let declarations = set
            .decls
            .iter()
            .map(|d| self.key(d.decl).ok_or("indeterminate definition-time declaration key"))
            .collect::<Result<_, _>>()?;
        let mut selected = BTreeMap::new();
        for (_, spec) in refs.specs_of(id) {
            let instance = self.key(spec.spec).ok_or("indeterminate instantiation key")?;
            let entity = spec
                .entity
                .filter(|_| spec.flags & REF_UNRESOLVED == 0)
                .ok_or("missing SpecRef callee")?;
            // Preserve specializations. Taking the template origin here
            // could turn two distinct selections into one.
            let callee = self.key(ast.strip_shadow(entity)).ok_or("indeterminate callee key")?;
            if selected.insert(instance, callee).is_some() {
                return Err("duplicate SpecRef instantiation");
            }
        }
        Ok(Lookup { role: row.role, declarations, adl: set.adl(), selected })
    }
}

impl Lookup {
    fn compare(&self, post: &Self) -> Result<(), &'static str> {
        if self.role != post.role {
            return Err("different written role");
        }
        if self.declarations != post.declarations {
            return Err("different definition-time found set");
        }
        if self.adl != post.adl {
            return Err("different ADL-pending state");
        }
        if self.selected.keys().ne(post.selected.keys()) {
            return Err("missing SpecRef for an instantiation");
        }
        if self.selected.values().ne(post.selected.values()) {
            return Err("different selected callee");
        }
        Ok(())
    }
}

impl Site {
    fn compare(&self, check: &mut Check<'_, '_>, placed: &[Placed]) -> Result<u64, &'static str> {
        let mut before = placed.iter().filter(|p| {
            p.path == self.edit.file
                && u64::from(p.hi) == self.edit.pre_hi
                && u64::from(p.lo) >= self.edit.pre_lo
                && p.dependent.is_some()
        });
        let mut never = 0;
        for post in &self.post {
            let id = before
                .next()
                .and_then(|p| p.dependent)
                .ok_or("missing pre-image dependent reference")?;
            check.lookup(id)?.compare(post)?;
            never += u64::from(post.selected.is_empty());
        }
        if before.next().is_some() {
            return Err("missing post-image dependent reference");
        }
        Ok(never)
    }
}

impl DependentChecks {
    pub(super) fn defer(
        &mut self,
        check: &mut Check<'_, '_>,
        index: usize,
        edit: &MarkableEdit,
        ids: Vec<WrittenRefId>,
        direct: Spelling,
    ) -> Spelling {
        let direct_only = ids.is_empty();
        let post = ids.into_iter().map(|id| check.lookup(id)).collect::<Result<_, _>>();
        match post {
            Err(cause) => failed(cause),
            Ok(post) => {
                self.sites.push(Site { index, edit: edit.clone(), post });
                if direct_only { direct } else { failed("awaiting pre-image") }
            }
        }
    }

    /// Whether this observer needs its pre-image even when the sums agree.
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    /// Replace provisional answers only for sites with a paired check.
    /// Return the global obligation index and number of uninstantiated
    /// patterns for each such site. The caller validates the pre-image
    /// against the map shard before publishing the updated answers.
    pub fn finish(
        &self,
        unit: &Unit<'_>,
        input: &Input<'_>,
        answers: &mut [Spelling],
    ) -> Vec<(u64, u64)> {
        let mut never = Vec::new();
        if self.sites.is_empty()
            || !std::ptr::eq(unit.ast(), input.ast)
            || !std::ptr::eq(unit.sm(), input.sm)
        {
            return never;
        }
        let placed = place_names(unit, input, Vec::new());
        let rules = RuleTable::empty();
        let mut check = Check::new(
            unit,
            input,
            &WalkInputs {
                rules: &rules,
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
            },
        );
        for site in &self.sites {
            let Some(answer) = answers.get_mut(site.index) else { continue };
            *answer = match site.compare(&mut check, &placed) {
                Err(cause) => failed(cause),
                // No dependent answer on either side. Preserve the
                // ordinary answer, including an unseen spelling.
                Ok(_) if site.post.is_empty() => continue,
                Ok(count) => {
                    if count != 0 {
                        never.push((site.edit.claim_id, count));
                    }
                    Spelling::Holds
                }
            };
        }
        never
    }
}
