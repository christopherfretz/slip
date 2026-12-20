//! The image store object, kind `IMAG`, version 1 (`spec/edits.md` §8, M4;
//! WP-464).

use crate::Digest;
use crate::image::ImageObject;
use crate::json::Value;
use crate::wire::{Decoder, Encoder};

use super::common::{
    JResult, Result, dec_opt, json_digest, json_opt, json_uv, malformed, read_digest, read_opt,
    read_record, read_uv,
};
use super::edits::{enc_opt, record};
use super::residue;
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, open, read_container, render_container,
    seal,
};

/// Section id 1 of `IMAG`.
const IMAGE: u64 = 1;

#[derive(Clone, Copy, Debug)]
enum Loc {
    Pass,
    Base,
    Residue(usize),
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.image";
        match self {
            Loc::Pass => format!("{S}.pass"),
            Loc::Base => format!("{S}.base"),
            Loc::Residue(i) => format!("{S}.residue[{i}]"),
        }
    }
}

fn violation(img: &ImageObject) -> Option<(Loc, &'static str)> {
    if img.pass == 0 {
        return Some((Loc::Pass, "pass is 0"));
    }
    if img.pass == 1 && img.base.is_some() {
        return Some((Loc::Base, "pass 1 has a base image"));
    }
    if img.pass > 1 && img.base.is_none() {
        return Some((Loc::Base, "pass above 1 has no base image"));
    }
    if let Some((i, what)) = residue::violation_paths(&img.residue) {
        return Some((Loc::Residue(i), what));
    }
    None
}

pub(super) fn check(img: &ImageObject) -> std::result::Result<(), (String, &'static str)> {
    violation(img).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(img: &ImageObject, extras: &[Extra<'_>]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.digest(&img.plan).uv(img.pass).digest(&img.flat).digest(&img.overlay);
    enc_opt(&mut e, img.base.as_ref(), |e, d| {
        e.digest(d);
    });
    e.digest(&img.declared);
    residue::encode(&mut e, &img.residue);
    seal(ImageObject::KIND, ImageObject::VERSION, &[(IMAGE, e.as_bytes())], extras)
}

pub(super) fn decode(bytes: &[u8]) -> Result<(ImageObject, Vec<Extra<'_>>, Digest)> {
    let opened = open(bytes, ImageObject::KIND, ImageObject::VERSION, [IMAGE])?;
    let [section] = opened.sections;
    let mut d = super::required(section, opened.end, "image has no image section")?;
    let plan = d.digest()?;
    let pass_at = d.offset();
    let pass = d.uv()?;
    let flat = d.digest()?;
    let overlay = d.digest()?;
    let base_at = d.offset();
    let base = dec_opt(&mut d, Decoder::digest)?;
    let declared = d.digest()?;
    let mut residue_offsets = Vec::new();
    let residue = residue::decode_list(&mut d, &mut residue_offsets)?;
    d.finish()?;
    let img = ImageObject { plan, pass, flat, overlay, base, declared, residue };
    if let Some((l, what)) = violation(&img) {
        let at = match l {
            Loc::Pass => pass_at,
            Loc::Base => base_at,
            Loc::Residue(i) => residue_offsets[i],
        };
        return Err(malformed(at, what));
    }
    Ok((img, opened.extras, opened.content_id))
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 1] = [SectionName { id: IMAGE, name: "image", required: true }];
const FIELDS: [&str; 7] = ["plan", "pass", "flat", "overlay", "base", "declared", "residue"];

pub(super) fn render(img: &ImageObject, extras: &[Extra<'_>]) -> Value {
    let body = record(
        FIELDS,
        [
            json_digest(&img.plan),
            json_uv(img.pass),
            json_digest(&img.flat),
            json_digest(&img.overlay),
            json_opt(img.base.as_ref(), json_digest),
            json_digest(&img.declared),
            residue::render(&img.residue),
        ],
    );
    render_container(ImageObject::KIND, ImageObject::VERSION, &NAMES, vec![("image", body)], extras)
}

pub(super) fn read(value: &Value) -> JResult<(ImageObject, OwnedExtras)> {
    let sec = read_container(value, ImageObject::KIND, ImageObject::VERSION, &NAMES)?;
    let [Some(body)] = sec.known else {
        unreachable!("required section image present");
    };
    let at = At::Root;
    let at = at.key("sections");
    let at = at.key("image");
    let [plan, pass, flat, overlay, base, declared, residue] = read_record(body, &at, FIELDS)?;
    let img = ImageObject {
        plan: read_digest(plan, &at.key("plan"))?,
        pass: read_uv(pass, &at.key("pass"))?,
        flat: read_digest(flat, &at.key("flat"))?,
        overlay: read_digest(overlay, &at.key("overlay"))?,
        base: read_opt(base, &at.key("base"), read_digest)?,
        declared: read_digest(declared, &at.key("declared"))?,
        residue: residue::read_list_value(residue, &at.key("residue"))?,
    };
    if let Some((l, what)) = violation(&img) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((img, sec.extras))
}
