//! WP-997. A namespace that lands beside another entity of its name
//! (`spec/landed/migrate/WP-997.md`). The front end names both in one error. A namespace
//! is no unit of the plan, so what the list says of one is from the survey's openings.
use super::*;
use slip_model::keys::Parent;
use slip_model::migrate::{MigrateRule, namespace_parent};

/// A namespace of the moving root that owned files open.
#[derive(Debug, Default)]
pub(in super::super) struct Space {
    pub name: String,
    /// Where each of its openings has its name, or starts if a macro writes that.
    pub openings: BTreeSet<(Vec<u8>, u64)>,
    /// The units that it has, at any depth.
    pub units: BTreeSet<Digest>,
}

impl Space {
    pub fn files(&self) -> usize {
        self.openings.iter().map(|(path, _)| path).collect::<BTreeSet<_>>().len()
    }
}

/// By the key of the namespace before the edits.
pub(in super::super) type Spaces = BTreeMap<Digest, Space>;

impl Judged<'_> {
    /// Every named namespace of the moving root that an owned file opens: one of the
    /// destination does not move. It is read once, and only for a reader with such an error.
    fn read_spaces(&self) -> Spaces {
        let files = &self.basis.request.1.ownership;
        let [from, to] = [&self.basis.args.from, &self.basis.args.to].map(|p| p.to_string_lossy());
        let Ok(rule) = MigrateRule::parse(&from, &to) else { return Spaces::new() };
        let mut all = BTreeMap::<Vec<Vec<u8>>, Space>::new();
        let read = self.p.survey.each_opening(self.basis.store, |file, opening| {
            let path = opening.namespace_path;
            if path.iter().any(Vec::is_empty)
                || !path.starts_with(&rule.from)
                || !files.is_owned(file)
            {
                return;
            }
            // A member is one of each namespace around it.
            for depth in rule.from.len()..=path.len() {
                let of = all.entry(path[..depth].to_vec()).or_default();
                of.units.extend(opening.members.iter().map(|member| member.key));
            }
            let lo = opening.name.map_or(opening.open_offset, |(lo, _)| lo);
            all.entry(path).or_default().openings.insert((file.to_vec(), lo));
        });
        // Without the facts nothing can be said of a namespace, and its error is a gap.
        if read.is_err() {
            return Spaces::new();
        }
        let named = all.into_iter().filter_map(|(path, mut space)| {
            let Parent::Unit(key) = namespace_parent(&path) else { return None };
            space.name = String::from_utf8_lossy(&path.join(&b"::"[..])).into_owned();
            Some((key, space))
        });
        named.collect()
    }

    /// The moving namespace `key`, if an error of this list is of a namespace.
    pub(super) fn space(&self, key: &Digest) -> Option<&Space> {
        self.spaces.get()?.get(key)
    }

    /// How often, and in how many files, the moving namespace of `item` is opened.
    pub(super) fn opened(&self, item: &Item) -> Vec<(&'static str, Value)> {
        let Some(space) = item.subjects.iter().find_map(|key| self.space(key)) else {
            return Vec::new();
        };
        let (openings, files) = (space.openings.len() as u64, space.files() as u64);
        vec![("openings", json_u64(openings)), ("opening_files", json_u64(files))]
    }

    /// A namespace and another entity of its name that one error names, of which one
    /// moves. The error is of one of the two declarations: a use that is ambiguous
    /// names both too, and only follows. As for one key, the rule has to give each the
    /// key that it has in the image.
    pub(super) fn beside_namespace(&self, about: &About) -> Option<Collision> {
        let own = about.image.as_ref()?;
        if !about.twice.iter().any(|row| row.written == *own) {
            return None;
        }
        // A using-declaration is one declaration, whatever it brings in.
        let rows = || about.twice.iter().filter(|row| row.kind != KeyKind::UsingShadow);
        // A macro that opens namespaces of one name writes all of them at one place. The
        // two of the error are of one scope.
        let of = |opening: &Declared| {
            let others = rows().filter(|row| {
                let rest = row.name.strip_prefix(&opening.name);
                row.kind != KeyKind::Namespace
                    && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('('))
            });
            others.collect::<Vec<_>>()
        };
        let openings = rows().filter(|row| row.kind == KeyKind::Namespace);
        let mut pairs = openings.map(|opening| (opening, of(opening)));
        let (opening, others) = pairs.find(|(_, others)| !others.is_empty())?;
        let other = *others.first()?;
        let ruled = |row: &Declared| row.source.filter(|source| source.key == row.key);
        let (space, unit) = (ruled(opening)?, ruled(other)?);
        let before = |row: &Declared| {
            let (path, offset) = &row.written;
            (path.clone(), blame::before(self.image.0, path, *offset))
        };
        let met = |rows: &[&Declared]| {
            let met = rows.iter().filter(|row| ruled(row).is_some()).map(|row| {
                let read_only = !self.basis.request.1.ownership.is_owned(&row.expanded.0);
                (
                    row.key,
                    Met { name: row.name.clone(), kind: Some(row.kind), read_only, keyless: false },
                )
            });
            met.collect()
        };
        let at = |(path, lo): &(Vec<u8>, u64)| self.at(path, *lo);
        if space.unit != space.key {
            let of = self.spaces.get_or_init(|| self.read_spaces()).get(&space.unit)?;
            // One place for all the readers, whichever opening each of them has first.
            let first = of.openings.first()?;
            let image = (*first == before(opening)).then(|| opening.written.clone());
            return Some(Collision {
                movers: BTreeSet::from([space.unit]),
                met: met(&others),
                at: at(first),
                image,
                other: Some(at(&before(other))),
            });
        }
        // An enumerator moves with its enumeration.
        let unit = self.p.survey.unit(unit.unit).filter(|unit| self.image.1.contains(unit))?;
        Some(Collision {
            movers: BTreeSet::from([unit]),
            met: met(&[opening]),
            at: at(&before(other)),
            image: Some(other.written.clone()),
            other: Some(at(&before(opening))),
        })
    }
}
