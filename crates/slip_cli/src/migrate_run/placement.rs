//! Closes Kiln's placement assumptions over an entire migration plan.
//! Provisional maps discover names. They are never reduced to an edit set.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_kiln::Unit;
use slip_kiln::openings::{ExternalMacroNeutrality, PlacementOptions};
use slip_model::json::Value;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, Observer};

use crate::commands::Failure;

#[derive(Clone, Debug)]
pub(crate) enum Pass {
    Discover,
    Check(BTreeSet<String>),
    Plan(BTreeSet<String>),
}

impl Pass {
    pub(crate) fn options(&self) -> PlacementOptions {
        match self {
            Self::Discover => PlacementOptions::with_a5_discover_all(),
            Self::Check(_) => PlacementOptions::off(),
            Self::Plan(names) => PlacementOptions::with_a5_allowlist(names.iter().cloned()),
        }
    }

    fn write(&self, dir: &Path) -> Result<(), Failure> {
        let mut enc = Encoder::new();
        match self {
            Self::Discover => {
                enc.u8(0);
            }
            Self::Check(names) => {
                enc.u8(1);
                encode_names(&mut enc, names);
            }
            Self::Plan(names) => {
                enc.u8(2);
                encode_names(&mut enc, names);
            }
        }
        let path = dir.join("placement-request");
        fs::write(&path, enc.into_bytes())
            .map_err(|err| Failure::Input(format!("{}: {err}", path.display())))?;
        Ok(())
    }

    pub(crate) fn read(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join("placement-request");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(format!("{}: {err}", path.display())),
        };
        let mut dec = Decoder::new(&bytes);
        let pass = match dec.u8().map_err(|err| err.to_string())? {
            0 => Self::Discover,
            1 => Self::Check(decode_names(&mut dec)?),
            2 => Self::Plan(decode_names(&mut dec)?),
            _ => return Err("invalid placement pass".to_owned()),
        };
        dec.finish().map_err(|err| err.to_string())?;
        Ok(Some(pass))
    }

    pub(crate) fn evidence(&self, unit: &Unit<'_>) -> Evidence {
        match self {
            Self::Discover => {
                let discovery = unit.take_placement_discovery();
                Evidence {
                    names: discovery.names,
                    unknown: discovery.unknown,
                    refused: BTreeMap::new(),
                }
            }
            Self::Check(names) | Self::Plan(names) => {
                let refused = names
                    .iter()
                    .filter_map(|name| {
                        let verdict = unit.external_macro_neutrality(name);
                        let reason = match verdict {
                            ExternalMacroNeutrality::HeadNeutral => return None,
                            ExternalMacroNeutrality::Unknown(reason) => {
                                format!("unknown: {reason:?}")
                            }
                            ExternalMacroNeutrality::NonNeutral(at) => {
                                format!("non-neutral: {}:{}: {:?}", at.file, at.line, at.reason)
                            }
                        };
                        Some((name.clone(), reason))
                    })
                    .collect();
                Evidence { names: names.clone(), unknown: 0, refused }
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Evidence {
    names: BTreeSet<String>,
    unknown: u64,
    refused: BTreeMap<String, String>,
}

impl Evidence {
    pub(crate) fn publish(&self, dir: &Path, observer: &Digest) -> Result<(), String> {
        let mut enc = Encoder::new();
        encode_names(&mut enc, &self.names);
        enc.uv(self.unknown);
        enc.count(self.refused.len());
        for (name, reason) in &self.refused {
            enc.str(name);
            enc.str(reason);
        }
        let path = dir.join(format!("{observer}.placement"));
        let tmp = dir.join(format!(".{observer}.placement.{}.tmp", std::process::id()));
        fs::write(&tmp, enc.into_bytes()).map_err(|err| format!("{}: {err}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|err| format!("{}: {err}", path.display()))
    }

    fn read(dir: &Path, observer: &Digest) -> Result<Option<Self>, Failure> {
        let path = dir.join(format!("{observer}.placement"));
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(Failure::Input(format!("{}: {err}", path.display()))),
        };
        let decode = || -> Result<Self, String> {
            let mut dec = Decoder::new(&bytes);
            let names = decode_names(&mut dec)?;
            let unknown = dec.uv().map_err(|err| err.to_string())?;
            let mut refused = BTreeMap::new();
            for _ in 0..dec.count().map_err(|err| err.to_string())? {
                let name = dec.str().map_err(|err| err.to_string())?;
                let reason = dec.str().map_err(|err| err.to_string())?;
                if !names.contains(name)
                    || refused.insert(name.to_owned(), reason.to_owned()).is_some()
                {
                    return Err("invalid refused placement name".to_owned());
                }
            }
            dec.finish().map_err(|err| err.to_string())?;
            Ok(Self { names, unknown, refused })
        };
        decode().map(Some).map_err(|err| Failure::Input(format!("{}: {err}", path.display())))
    }
}

fn encode_names(enc: &mut Encoder, names: &BTreeSet<String>) {
    enc.count(names.len());
    for name in names {
        enc.str(name);
    }
}

fn decode_names(dec: &mut Decoder<'_>) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for _ in 0..dec.count().map_err(|err| err.to_string())? {
        let name = dec.str().map_err(|err| err.to_string())?;
        if name.is_empty() || !names.insert(name.to_owned()) {
            return Err("invalid placement name set".to_owned());
        }
    }
    Ok(names)
}

#[derive(Debug, Default)]
pub(super) struct Report {
    requested: bool,
    enabled: bool,
    allowed: BTreeSet<String>,
    refused: BTreeMap<String, (Digest, String)>,
    unknown_dependencies: u64,
}

impl Report {
    pub(super) fn new(requested: bool, complete_population: bool) -> Self {
        Self { requested, enabled: requested && complete_population, ..Self::default() }
    }

    /// Discovers and closes the assumption set for this exact projected basis.
    /// High rounds keep provisional shards out of normal reduction and judge passes.
    pub(super) fn prepare(
        &mut self,
        round: u64,
        sites: &Path,
        observers: &[Observer],
        mut run: impl FnMut(u64, &Path) -> Result<(), Failure>,
    ) -> Result<BTreeSet<String>, Failure> {
        let mut allowed = BTreeSet::new();
        if !self.enabled {
            return Ok(allowed);
        }
        let probe_round =
            round.checked_mul(2).filter(|n| *n < 1 << 62).map(|n| n | (1 << 62)).ok_or_else(
                || Failure::Input("migrate run: placement round limit exceeded".into()),
            )?;
        let discover = sites.join("placement-discover");
        let check = sites.join("placement-check");
        fs::create_dir(&discover)
            .map_err(|err| Failure::Input(format!("{}: {err}", discover.display())))?;
        Pass::Discover.write(&discover)?;
        run(probe_round, &discover)?;
        let names = self.discovery(&discover, observers)?;
        if !names.is_empty() {
            fs::create_dir(&check)
                .map_err(|err| Failure::Input(format!("{}: {err}", check.display())))?;
            Pass::Check(names.clone()).write(&check)?;
            run(probe_round + 1, &check)?;
            allowed = self.close(&check, observers, &names)?;
            if !allowed.is_empty() {
                Pass::Plan(allowed.clone()).write(sites)?;
            }
        }
        Ok(allowed)
    }

    pub(super) fn validate_plan(
        &mut self,
        sites: &Path,
        observers: &[Observer],
        allowed: &BTreeSet<String>,
    ) -> Result<(), Failure> {
        if !allowed.is_empty() && self.close(sites, observers, allowed)? != *allowed {
            return Err(Failure::Input(
                "migrate run: placement evidence changed during planning; rerun on stable inputs"
                    .to_owned(),
            ));
        }
        self.allowed.extend(allowed.iter().cloned());
        Ok(())
    }

    fn discovery(
        &mut self,
        dir: &Path,
        observers: &[Observer],
    ) -> Result<BTreeSet<String>, Failure> {
        let mut names = BTreeSet::new();
        for observer in observers {
            if let Some(evidence) = Evidence::read(dir, &observer.id)? {
                names.extend(evidence.names);
                self.unknown_dependencies += evidence.unknown;
            }
        }
        Ok(names)
    }

    /// An absent answer is no evidence of neutrality. Every requested name
    /// needs an explicit result from every observer, including unrelated TUs.
    fn close(
        &mut self,
        dir: &Path,
        observers: &[Observer],
        names: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, Failure> {
        let mut allowed = names.clone();
        for observer in observers {
            let evidence = Evidence::read(dir, &observer.id)?.filter(|ev| ev.names == *names);
            for name in names {
                let refusal = match &evidence {
                    Some(ev) => ev.refused.get(name).map(String::as_str),
                    None => Some("no complete observer answer"),
                };
                if let Some(reason) = refusal {
                    allowed.remove(name);
                    self.refused
                        .entry(name.clone())
                        .or_insert_with(|| (observer.id, reason.to_owned()));
                }
            }
        }
        Ok(allowed)
    }

    pub(super) fn json(&self) -> Value {
        use super::{json_obj, json_u64};
        json_obj(vec![(
            "a5",
            json_obj(vec![
                ("requested", Value::Bool(self.requested)),
                ("enabled", Value::Bool(self.enabled)),
                ("allowed", Value::Array(self.allowed.iter().cloned().map(Value::Str).collect())),
                (
                    "refused",
                    Value::Array(
                        self.refused
                            .iter()
                            .map(|(name, (observer, reason))| {
                                json_obj(vec![
                                    ("name", Value::Str(name.clone())),
                                    ("observer", Value::Str(observer.to_string())),
                                    ("reason", Value::Str(reason.clone())),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("unknown_dependencies", json_u64(self.unknown_dependencies)),
            ]),
        )])
    }
}
