use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::carto::GlobeTerrain;
use crate::catalog::BiomeId;
use crate::error::AtlasError;
use crate::mandelbrot::ViewportWarp;
use crate::prng::Sha256Rng;
use crate::topology::{SpherePoint, TorusPoint, sphere_random, sphere_sites, torus_sites};
use crate::visual::{CousinPairInfo, Family, Palette, Scale, VisualDna, cousins, path_digest};

pub const L1_COUNT: usize = 16;
pub const L2_COUNT: usize = 16;
pub const L3_COUNT: usize = 16;
pub const L4_COUNT: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlacedLand {
    pub r_idx: u8,
    pub position: SpherePoint,
    pub biome: BiomeId,
    pub dna: VisualDna,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlacedDistrict {
    pub d_idx: u8,
    pub position: TorusPoint,
    pub dna: VisualDna,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedZone {
    pub b_idx: u8,
    pub dna: VisualDna,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlacedObject {
    pub o_idx: u8,
    pub position: TorusPoint,
    pub dna: VisualDna,
}

#[derive(Debug, Clone)]
pub struct World {
    salt: String,
    viewport: ViewportWarp,
    lands: Vec<PlacedLand>,
    palette: Palette,
}

impl World {
    pub fn new(salt: &str) -> Self {
        let salt = Self::normalize_salt(salt);
        let viewport = ViewportWarp::from_salt(&salt);
        let palette = Palette::for_salt(&salt);
        let lands = generate_lands(&salt, viewport, palette);
        Self {
            salt,
            viewport,
            lands,
            palette,
        }
    }

    pub fn normalize_salt(salt: &str) -> String {
        let trimmed = salt.trim();
        if trimmed.is_empty() {
            "planet-mandelbrot".to_owned()
        } else {
            trimmed.nfc().collect()
        }
    }

    pub fn salt(&self) -> &str {
        &self.salt
    }

    pub fn viewport(&self) -> ViewportWarp {
        self.viewport
    }

    pub fn lands(&self) -> &[PlacedLand] {
        &self.lands
    }

    pub fn land(&self, r_idx: u8) -> Result<&PlacedLand, AtlasError> {
        validate_index("L1", r_idx, L1_COUNT)?;
        Ok(&self.lands[usize::from(r_idx)])
    }

    pub fn districts(&self, r_idx: u8) -> Result<Vec<PlacedDistrict>, AtlasError> {
        let biome = self.land(r_idx)?.biome;
        let path = [r_idx];
        Ok(self
            .positioned_screen(
                ScreenInfo {
                    scale: Scale::Regional,
                    biome,
                    parent: &path,
                },
                L2_COUNT,
            )
            .enumerate()
            .map(|(i, (dna, position))| PlacedDistrict {
                d_idx: i as u8,
                position,
                dna,
            })
            .collect())
    }

    pub fn zones(&self, r_idx: u8, d_idx: u8) -> Result<Vec<PlacedZone>, AtlasError> {
        validate_index("L2", d_idx, L2_COUNT)?;
        let biome = self.land(r_idx)?.biome;
        let path = [r_idx, d_idx];
        Ok(self
            .screen(ScreenInfo {
                scale: Scale::Parachute,
                biome,
                parent: &path,
            })
            .into_iter()
            .enumerate()
            .map(|(i, dna)| PlacedZone {
                b_idx: i as u8,
                dna,
            })
            .collect())
    }

    pub fn objects(
        &self,
        r_idx: u8,
        d_idx: u8,
        b_idx: u8,
    ) -> Result<Vec<PlacedObject>, AtlasError> {
        validate_index("L2", d_idx, L2_COUNT)?;
        validate_index("L3", b_idx, L3_COUNT)?;
        let biome = self.land(r_idx)?.biome;
        let path = [r_idx, d_idx, b_idx];
        Ok(self
            .positioned_screen(
                ScreenInfo {
                    scale: Scale::Ground,
                    biome,
                    parent: &path,
                },
                L4_COUNT,
            )
            .enumerate()
            .map(|(i, (dna, position))| PlacedObject {
                o_idx: i as u8,
                position,
                dna,
            })
            .collect())
    }

    fn positioned_screen(
        &self,
        info: ScreenInfo<'_>,
        count: usize,
    ) -> impl Iterator<Item = (VisualDna, TorusPoint)> {
        let mut rng = Sha256Rng::from_domain_seed(
            "fractal-atlas:v2:torus-sites",
            &format!("{}|{}", self.salt, hex::encode(info.parent)),
        );
        self.screen(info)
            .into_iter()
            .zip(torus_sites(&mut rng, count))
    }

    pub(crate) fn validate_stop(&self, path: [u8; 4]) -> Result<(), AtlasError> {
        let [r, d, b, o] = path;
        validate_index("L1", r, L1_COUNT)?;
        validate_index("L2", d, L2_COUNT)?;
        validate_index("L3", b, L3_COUNT)?;
        validate_index("L4", o, L4_COUNT)
    }

    fn screen_rng(&self, parent: &[u8]) -> Sha256Rng {
        Sha256Rng::from_domain_seed(
            "fractal-atlas:v2:screen",
            &format!("{}|{}", self.salt, hex::encode(parent)),
        )
    }

    fn screen(&self, info: ScreenInfo<'_>) -> Vec<VisualDna> {
        let ScreenInfo {
            scale,
            biome,
            parent,
        } = info;
        let families = Family::for_biome(scale, biome);
        let mut slots: Vec<_> = (0..families.len() * 2).map(|i| i as u8).collect();
        self.screen_rng(parent).shuffle(&mut slots);

        let mut placed = Vec::with_capacity(slots.len());
        for (&family, group) in families.iter().zip(slots.chunks_exact(2)) {
            let indices = [group[0], group[1]];
            let paths = indices.map(|idx| {
                let mut path = [u8::MAX; 4];
                path[..parent.len()].copy_from_slice(parent);
                path[parent.len()] = idx;
                path_digest(&self.salt, path)
            });
            placed.extend(indices.into_iter().zip(cousins(CousinPairInfo {
                biome,
                family,
                palette: self.palette,
                paths,
            })));
        }
        placed.sort_by_key(|&(idx, _)| idx);
        placed.into_iter().map(|(_, dna)| dna).collect()
    }
}

struct ScreenInfo<'a> {
    scale: Scale,
    biome: BiomeId,
    parent: &'a [u8],
}

fn validate_index(level: &'static str, index: u8, count: usize) -> Result<(), AtlasError> {
    if usize::from(index) >= count {
        return Err(AtlasError::SlotOutOfRange {
            level,
            index,
            max: (count - 1) as u8,
        });
    }
    Ok(())
}

struct LandSite {
    idx: u8,
    position: SpherePoint,
    land: f64,
    gradient: f64,
    frost: f64,
}

fn generate_lands(salt: &str, viewport: ViewportWarp, palette: Palette) -> Vec<PlacedLand> {
    let mut rng = Sha256Rng::from_domain_seed("fractal-atlas:v2:lands", salt);
    let terrain = GlobeTerrain::new(viewport);
    let frost_axis = sphere_random(&mut rng);
    let mut sites: Vec<_> = sphere_sites(&mut rng, L1_COUNT)
        .into_iter()
        .enumerate()
        .map(|(idx, position)| {
            let (land, gradient) = terrain.scores(position);
            let frost = terrain.elevation(std::array::from_fn(|axis| {
                position[(axis + 1) % 3] * 0.7 + frost_axis[axis] * 0.3
            }));
            LandSite {
                idx: idx as u8,
                position,
                land,
                gradient,
                frost,
            }
        })
        .collect();

    // Give each biome a family, then choose which two biomes get a second pair.
    let mut extra = BiomeId::ALL;
    rng.shuffle(&mut extra);
    let count = |biome| if extra[..2].contains(&biome) { 4 } else { 2 };

    use BiomeId::{Coast, Desert, Forest, Ocean, Polar, Volcanic};
    sites.sort_by(|a, b| a.land.total_cmp(&b.land));
    let ocean: Vec<_> = sites.drain(..count(Ocean)).collect();
    sites.sort_by(|a, b| b.gradient.total_cmp(&a.gradient));
    let coast: Vec<_> = sites.drain(..count(Coast)).collect();
    sites.sort_by(|a, b| b.frost.total_cmp(&a.frost));
    let polar: Vec<_> = sites.drain(..count(Polar)).collect();
    sites.sort_by(|a, b| b.land.total_cmp(&a.land));
    let volcanic: Vec<_> = sites.drain(..count(Volcanic)).collect();
    rng.shuffle(&mut sites);
    let desert: Vec<_> = sites.drain(..count(Desert)).collect();
    let mut placed = Vec::with_capacity(L1_COUNT);

    for (biome, mut sites) in [
        (Ocean, ocean),
        (Coast, coast),
        (Polar, polar),
        (Desert, desert),
        (Volcanic, volcanic),
        (Forest, sites),
    ] {
        let mut families = Family::for_biome(Scale::Orbit, biome).to_vec();
        rng.shuffle(&mut families);
        rng.shuffle(&mut sites);
        for (family, group) in families.into_iter().zip(sites.chunks_exact(2)) {
            let paths = [group[0].idx, group[1].idx]
                .map(|idx| path_digest(salt, [idx, u8::MAX, u8::MAX, u8::MAX]));
            let pair = cousins(CousinPairInfo {
                biome,
                family,
                palette,
                paths,
            });
            for (site, dna) in group.iter().zip(pair) {
                placed.push(PlacedLand {
                    r_idx: site.idx,
                    position: site.position,
                    biome,
                    dna,
                });
            }
        }
    }
    placed.sort_by_key(|land| land.r_idx);
    placed
}
