use std::collections::HashMap;
use std::fmt::Write;

use atlas_core::{BiomeId, Family, Hsl, Scale, VisualDna};
use web_sys::HtmlImageElement;

mod ground;
mod neighborhood;
mod orbit;
mod regional;

#[derive(Default)]
pub struct IconAtlas {
    cache: HashMap<VisualDna, HtmlImageElement>,
    on_load: Option<js_sys::Function>,
}

impl IconAtlas {
    pub fn set_on_load(&mut self, callback: js_sys::Function) {
        self.on_load = Some(callback);
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    pub fn get_or_load(&mut self, dna: VisualDna) -> Option<&HtmlImageElement> {
        // Keep a few neighboring screens hot without retaining every world visited.
        if self.cache.len() >= 256 && !self.cache.contains_key(&dna) {
            self.clear();
        }
        let entry = self.cache.entry(dna);
        let img = match entry {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let img = HtmlImageElement::new().ok()?;
                img.set_onload(self.on_load.as_ref());
                img.set_src(&format!(
                    "data:image/svg+xml,{}",
                    js_sys::encode_uri_component(&render_svg(dna))
                ));
                entry.insert(img)
            }
        };
        (img.complete() && img.natural_width() > 0).then_some(img)
    }
}

fn color(
    Hsl {
        hue,
        saturation,
        lightness,
    }: Hsl,
) -> String {
    format!("hsl({hue},{saturation}%,{lightness}%)")
}

pub fn render_svg(dna: VisualDna) -> String {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 48 48">"#,
    );
    let scale = dna.family.scale();
    if scale == Scale::Orbit {
        orbit::write_style(&mut svg, dna);
    } else {
        write_style(&mut svg, dna);
    }
    if matches!(scale, Scale::Parachute | Scale::Ground) {
        write_ground(&mut svg, dna);
    }
    let sx = f64::from(dna.width_percent) / 100.0 * if dna.mirrored { -1.0 } else { 1.0 };
    let sy = f64::from(dna.height_percent) / 100.0;
    let tilt = dna.tilt;
    let pivot = match scale {
        Scale::Orbit | Scale::Regional => 24,
        Scale::Parachute | Scale::Ground => 36,
    };
    let _ = write!(
        svg,
        r##"<g transform="translate(24 24) scale(.94) translate(-24 -24) translate(24 {pivot}) rotate({tilt}) scale({sx:.2} {sy:.2}) translate(-24 -{pivot})" stroke="#17232b" stroke-width="1.15" stroke-linecap="round" stroke-linejoin="round">"##
    );
    draw_subject(&mut svg, dna);
    svg.push_str("</g></svg>");
    svg
}

fn write_style(svg: &mut String, dna: VisualDna) {
    let primary = color(dna.primary);
    let secondary = color(dna.secondary);
    let accent = color(dna.accent);
    let _ = write!(
        svg,
        r##"<defs><linearGradient id="subject" x1="20%" y1="0%" x2="75%" y2="100%"><stop stop-color="{primary}"/><stop offset="1" stop-color="{secondary}"/></linearGradient></defs><style>.p{{fill:url(#subject);stroke:#101b28;filter:drop-shadow(0 1px 1.2px #101b28)}}.s{{fill:{secondary}}}.m{{fill:none;stroke:{accent};stroke-width:1.45}}.water{{fill:#175178;stroke:#102838}}.lava{{fill:#b83027;stroke:#601729}}</style>"##
    );
}

fn write_ground(svg: &mut String, dna: VisualDna) {
    let (soil, edge) = match dna.biome {
        BiomeId::Ocean => ("#17516a", "#7ccee0"),
        BiomeId::Coast => ("#486c62", "#dfc38d"),
        BiomeId::Polar => ("#94bec9", "#effaff"),
        BiomeId::Desert => ("#aa7448", "#f4ce90"),
        BiomeId::Volcanic => ("#58413c", "#e08a59"),
        BiomeId::Forest => ("#406c4f", "#a9bd7a"),
    };
    let bend = 5 + dna.ground_seed % 6;
    let baseline = match dna.family {
        Family::Parachute(_) => {
            format!("M3 38Q{bend} 31 22 33Q38 31 45 38Q39 46 19 44Q6 45 3 38Z")
        }
        Family::Ground(_) => {
            format!("M4 40Q{bend} 36 23 37Q37 35 44 39Q41 44 25 44Q9 45 4 40Z")
        }
        _ => unreachable!("only close-range landmarks have foreground"),
    };
    let _ = write!(
        svg,
        r#"<path d="{baseline}" fill="{soil}" stroke="{edge}" stroke-width=".8" opacity=".8"/>"#
    );
    for index in 0..4 {
        let shift = index * 6;
        let x = 7 + index * 9 + (dna.ground_seed >> shift) % 4;
        let y = 39 + (dna.ground_seed >> (shift + 2)) % 3;
        let rx = 1 + (dna.ground_seed >> (shift + 3)) % 3;
        let _ = write!(
            svg,
            r#"<ellipse cx="{x}" cy="{y}" rx="{rx}" ry=".7" fill="{edge}" opacity=".72"/>"#
        );
    }
}

fn draw_subject(svg: &mut String, dna: VisualDna) {
    let mut art = Art {
        svg,
        form: usize::from(dna.archetype),
        contour: i32::from(dna.contour) * 7 / 256,
        detail: dna.detail,
    };
    match dna.family {
        Family::Orbit(family) => orbit::draw(&mut art, family),
        Family::Regional(family) => regional::draw(&mut art, family),
        Family::Parachute(family) => neighborhood::draw(&mut art, family),
        Family::Ground(family) => ground::draw(&mut art, family),
    }
}

struct Art<'a> {
    svg: &'a mut String,
    form: usize,
    contour: i32,
    detail: u8,
}

impl Art<'_> {
    fn path(&mut self, class: &str, path: impl std::fmt::Display) {
        let _ = write!(self.svg, r#"<path class="{class}" d="{path}"/>"#);
    }

    fn neighborhood_detail(&mut self) {
        let x = 5 + self.contour;
        let path = if self.detail == 0 {
            "l7-3m18 3 6-2"
        } else {
            "q4 3 9 2m12-2 7 1"
        };
        self.path("m", format_args!("M{x} 38{path}"));
    }

    fn ground_detail(&mut self) {
        let x = 4 + self.contour;
        let path = if self.detail == 0 {
            "l7-2m20 2 4-2"
        } else {
            "q4 2 8 0m18 0 4 2"
        };
        self.path("m", format_args!("M{x} 40{path}"));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use atlas_core::{BiomeId, Family, Scale, VisualDna, World};
    use roxmltree::Document;

    use super::{draw_subject, render_svg};

    #[test]
    fn levels_share_neither_family_ids_nor_svg_silhouettes() {
        let mut family_ids = HashSet::new();
        let mut names = HashSet::new();
        let mut silhouettes = HashSet::new();
        let world = World::new("home");
        for biome in BiomeId::ALL {
            for scale in Scale::ALL {
                let catalog = Family::for_biome(scale, biome);
                assert_eq!(catalog.len(), if scale == Scale::Orbit { 4 } else { 8 });
                for &family in catalog {
                    assert_eq!(family.scale(), scale);
                    let id = serde_json::to_string(&family).expect("family serializes as an ID");
                    assert!(family_ids.insert(id), "repeated ID for {family:?}");
                    assert!(names.insert(family.label()), "repeated name for {family:?}");
                    for archetype in [0, 1] {
                        // Hold the transforms, palette, and ornament constant.
                        let dna = VisualDna {
                            biome,
                            family,
                            archetype,
                            ..world.lands()[0].dna
                        };
                        let mut subject = String::from("<g>");
                        draw_subject(&mut subject, dna);
                        subject.push_str("</g>");
                        let doc = Document::parse(&subject).expect("well-formed subject template");
                        let silhouette = doc
                            .descendants()
                            .find(|node| node.attribute("class") == Some("p"))
                            .and_then(|node| node.attribute("d"))
                            .expect("every family needs a silhouette");
                        let template = silhouette.split_whitespace().collect::<String>();
                        assert!(
                            silhouettes.insert(template),
                            "reused silhouette for {family:?}, form {archetype}"
                        );
                        assert_screen([dna], 1);
                    }
                }
            }
        }
        assert_eq!(family_ids.len(), 168);
    }

    fn assert_screen(dna: impl IntoIterator<Item = VisualDna>, expected: usize) {
        let mut svgs = HashSet::new();
        for landmark in dna {
            let svg = render_svg(landmark);
            let doc = Document::parse(&svg).expect("well-formed SVG");
            let root = doc.root_element();
            assert!(root.has_tag_name(("http://www.w3.org/2000/svg", "svg")));
            assert_eq!(root.attribute("viewBox"), Some("0 0 48 48"));
            assert!(
                root.descendants()
                    .filter(|node| node.has_tag_name("path"))
                    .count()
                    >= 2
            );
            assert!(svgs.insert(svg), "duplicate SVG for {landmark:?}");
        }
        assert_eq!(svgs.len(), expected);
    }

    #[test]
    fn every_level_renders_unique_well_formed_siblings() {
        for seed in ["home", "secret"] {
            let world = World::new(seed);
            assert_screen(world.lands().iter().map(|land| land.dna), 16);
            for land in world.lands() {
                assert_screen(
                    world
                        .districts(land.r_idx)
                        .unwrap()
                        .into_iter()
                        .map(|d| d.dna),
                    16,
                );
                assert_screen(
                    world
                        .zones(land.r_idx, 2)
                        .unwrap()
                        .into_iter()
                        .map(|z| z.dna),
                    16,
                );
                assert_screen(
                    world
                        .objects(land.r_idx, 2, 5)
                        .unwrap()
                        .into_iter()
                        .map(|o| o.dna),
                    16,
                );
            }
        }
    }
}
