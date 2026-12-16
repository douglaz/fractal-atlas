use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::BiomeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scale {
    Orbit,
    Regional,
    Parachute,
    Ground,
}

impl Scale {
    pub const ALL: [Self; 4] = [Self::Orbit, Self::Regional, Self::Parachute, Self::Ground];
}

macro_rules! family_catalog {
    ($($scale:ident($kind:ident) {
        $($biome:ident => [$($family:ident: $label:literal),+]),+ $(,)?
    }),+ $(,)?) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
            #[serde(rename_all = "snake_case")]
            pub enum $kind {
                $($($family,)+)+
            }
        )+

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(untagged)]
        pub enum Family {
            $($scale($kind),)+
        }

        impl Family {
            pub const fn for_biome(scale: Scale, biome: BiomeId) -> &'static [Self] {
                match (scale, biome) {
                    $($(
                        (Scale::$scale, BiomeId::$biome) => &[
                            $(Self::$scale($kind::$family),)+
                        ],
                    )+)+
                }
            }

            pub const fn scale(self) -> Scale {
                match self {
                    $(Self::$scale(_) => Scale::$scale,)+
                }
            }

            pub const fn label(self) -> &'static str {
                match self {
                    $($( $(Self::$scale($kind::$family) => $label,)+ )+)+
                }
            }

            const fn palette_index(self) -> u16 {
                let within_scale = match self {
                    $(Self::$scale(family) => family as u16,)+
                };
                self.scale() as u16 * 48 + within_scale
            }
        }
    };
}

family_catalog! {
    Orbit(OrbitalFamily) {
        Ocean => [Atoll: "Atoll", Trench: "Trench", Gyre: "Gyre", Seamount: "Seamount"],
        Coast => [Archipelago: "Archipelago", Peninsula: "Peninsula", Delta: "Delta", Lagoon: "Lagoon"],
        Polar => [IceShelf: "Ice Shelf", IceCap: "Ice Cap", FjordBasin: "Fjord Basin", DriftBelt: "Drift Belt"],
        Desert => [DuneSea: "Dune Sea", SaltBasin: "Salt Basin", MesaPlateau: "Mesa Plateau", CanyonRift: "Canyon Rift"],
        Volcanic => [Caldera: "Caldera", LavaRift: "Lava Rift", AshBasin: "Ash Basin", ObsidianRidge: "Obsidian Ridge"],
        Forest => [EmeraldValley: "Emerald Valley", Highland: "Highland", LakeBasin: "Lake Basin", TimberPlateau: "Timber Plateau"],
    },
    Regional(RegionalFamily) {
        Ocean => [SunkenReef: "Sunken Reef", AbyssalVent: "Abyssal Vent", WreckField: "Wreck Field", DrownedRuins: "Drowned Ruins", BlueHole: "Blue Hole", SeamountRidge: "Seamount Ridge", BrineLake: "Brine Lake", CoralWall: "Coral Wall"],
        Coast => [Harbor: "Harbor", Lighthouse: "Lighthouse", SeaArch: "Sea Arch", Estuary: "Estuary", CliffHeadland: "Cliff Headland", AtollLagoon: "Atoll Lagoon", SeaFort: "Sea Fort", Breakwater: "Breakwater"],
        Polar => [Outpost: "Outpost", Glacier: "Glacier", IceHarbor: "Ice Harbor", ThermalBasin: "Thermal Basin", IceCave: "Ice Cave", RadarPeak: "Radar Peak", FrozenFall: "Frozen Fall", MoraineRidge: "Moraine Ridge"],
        Desert => [Oasis: "Oasis", Pyramid: "Pyramid", Citadel: "Citadel", CanyonSlot: "Canyon Slot", SandTemple: "Sand Temple", SaltPan: "Salt Pan", RockArch: "Rock Arch", CaravanWell: "Caravan Well"],
        Volcanic => [Volcano: "Volcano", MagmaLake: "Magma Lake", ObsidianFort: "Obsidian Fort", Foundry: "Foundry", LavaFall: "Lava Fall", BasaltWall: "Basalt Wall", SulfurField: "Sulfur Field", MeteorCrater: "Meteor Crater"],
        Forest => [Village: "Village", Castle: "Castle", Lake: "Lake", Waterfall: "Waterfall", RiverBend: "River Bend", HillFort: "Hill Fort", Abbey: "Abbey", Clearing: "Clearing"],
    },
    Parachute(NeighborhoodFamily) {
        Ocean => [Galleon: "Galleon", Submarine: "Submarine", DivingBell: "Diving Bell", KelpGrove: "Kelp Grove", AnemoneBed: "Anemone Bed", SeaDome: "Sea Dome", AnchorYard: "Anchor Yard", SubHangar: "Sub Hangar"],
        Coast => [Sailboat: "Sailboat", Catamaran: "Catamaran", Boathouse: "Boathouse", WoodPier: "Wood Pier", PalmGrove: "Palm Grove", MarketStall: "Market Stall", Drydock: "Drydock", Boardwalk: "Boardwalk"],
        Polar => [Igloo: "Igloo", Chalet: "Chalet", Snowcat: "Snowcat", Icebreaker: "Icebreaker", SpruceGrove: "Spruce Grove", SkiSlope: "Ski Slope", SaunaDeck: "Sauna Deck", CampTent: "Camp Tent"],
        Desert => [BedouinTent: "Bedouin Tent", Pueblo: "Pueblo", WindTower: "Wind Tower", CactusPatch: "Cactus Patch", DatePalm: "Date Palm", SundialPlaza: "Sundial Plaza", BazaarStall: "Bazaar Stall", KilnYard: "Kiln Yard"],
        Volcanic => [ForgeAnvil: "Forge Anvil", CrystalSpire: "Crystal Spire", DarkTower: "Dark Tower", ChainBridge: "Chain Bridge", SmelterKiln: "Smelter Kiln", RuneCircle: "Rune Circle", BrazierCourt: "Brazier Court", LavaBridge: "Lava Bridge"],
        Forest => [Cottage: "Cottage", OakTree: "Oak Tree", Windmill: "Windmill", Bridge: "Bridge", Greenhouse: "Greenhouse", Gazebo: "Gazebo", Orchard: "Orchard", Fountain: "Fountain"],
    },
    Ground(GroundFamily) {
        Ocean => [Octopus: "Octopus", Jellyfish: "Jellyfish", Seahorse: "Seahorse", Starfish: "Starfish", ConchShell: "Conch Shell", PearlClam: "Pearl Clam", GlassFloat: "Glass Float", ShipBell: "Ship Bell"],
        Coast => [Crab: "Crab", Turtle: "Turtle", Pelican: "Pelican", Driftwood: "Driftwood", ScallopShell: "Scallop Shell", MessageBottle: "Message Bottle", RopeCoil: "Rope Coil", Buoy: "Buoy"],
        Polar => [ArcticFox: "Arctic Fox", SnowOwl: "Snow Owl", Penguin: "Penguin", Snowflake: "Snowflake", IcicleCluster: "Icicle Cluster", SkiPair: "Ski Pair", IceAxe: "Ice Axe", Thermos: "Thermos"],
        Desert => [Scorpion: "Scorpion", Scarab: "Scarab", Lizard: "Lizard", Amphora: "Amphora", OilLamp: "Oil Lamp", BloomCactus: "Bloom Cactus", AmmoniteFossil: "Ammonite Fossil", Hourglass: "Hourglass"],
        Volcanic => [RubyGem: "Ruby Gem", Geode: "Geode", ForgeHammer: "Forge Hammer", Dagger: "Dagger", DragonEgg: "Dragon Egg", Skull: "Skull", Chalice: "Chalice", Torch: "Torch"],
        Forest => [Butterfly: "Butterfly", Beetle: "Beetle", Mushroom: "Mushroom", Sunflower: "Sunflower", WoodStump: "Wood Stump", Beehive: "Beehive", Lantern: "Lantern", Basket: "Basket"],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hsl {
    pub hue: u16,
    pub saturation: u8,
    pub lightness: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisualDna {
    pub biome: BiomeId,
    pub family: Family,
    pub archetype: u8,
    pub palette_slot: u8,
    pub detail: u8,
    pub primary: Hsl,
    pub secondary: Hsl,
    pub accent: Hsl,
    pub mirrored: bool,
    pub tilt: i8,
    pub width_percent: u8,
    pub height_percent: u8,
    pub contour: u8,
    pub ground_seed: u32,
}

pub(crate) fn path_digest(salt: &str, path: [u8; 4]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"fractal-atlas:v2:dna");
    hash.update(salt.as_bytes());
    hash.update(path);
    hash.finalize().into()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Palette {
    hue: u16,
    saturation: u8,
    lightness: u8,
}

impl Palette {
    pub(crate) fn for_salt(salt: &str) -> Self {
        let hash = path_digest(salt, [u8::MAX; 4]);
        Self {
            hue: u16::from_le_bytes([hash[0], hash[1]]) % 360,
            saturation: hash[2] % 19,
            lightness: hash[3] % 11,
        }
    }

    fn harmony(self, family: Family, slot: u8, hash: [u8; 32]) -> [Hsl; 3] {
        let hue = (self.hue
            + family.palette_index() * 17
            + u16::from(slot) * 180
            + u16::from(hash[7] % 17))
            % 360;
        let lightness = [50, 66][usize::from(slot)] + self.lightness;
        [
            Hsl {
                hue,
                saturation: 68 + self.saturation,
                lightness,
            },
            Hsl {
                hue: (hue + 29 + u16::from(hash[8] % 36)) % 360,
                saturation: 58 + self.saturation,
                lightness: lightness - 13,
            },
            Hsl {
                hue: (hue + 157 + u16::from(hash[9] % 46)) % 360,
                saturation: 64 + self.saturation,
                lightness: 84 + self.lightness,
            },
        ]
    }
}

/// Rank the pair independently for shape, color, and structural detail.
pub(crate) struct CousinPairInfo {
    pub biome: BiomeId,
    pub family: Family,
    pub palette: Palette,
    pub paths: [[u8; 32]; 2],
}

pub(crate) fn cousins(info: CousinPairInfo) -> [VisualDna; 2] {
    let CousinPairInfo {
        biome,
        family,
        palette,
        paths,
    } = info;
    let second_first = |field: usize| {
        let start = field * 4;
        paths[1][start..start + 4] < paths[0][start..start + 4]
    };
    std::array::from_fn(|index| {
        let rank = |field| u8::from((index == 1) ^ second_first(field));
        let [archetype, palette_slot, detail] = [rank(0), rank(1), rank(2)];
        let hash = paths[index];
        let [primary, secondary, accent] = palette.harmony(family, palette_slot, hash);
        VisualDna {
            biome,
            family,
            archetype,
            palette_slot,
            detail,
            primary,
            secondary,
            accent,
            mirrored: hash[12] % 2 == 0,
            tilt: (hash[13] % 13) as i8 - 6,
            width_percent: 94 + hash[14] % 9,
            height_percent: 94 + hash[15] % 9,
            contour: hash[16],
            ground_seed: u32::from_le_bytes([hash[17], hash[18], hash[19], hash[20]]),
        }
    })
}
