use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BiomeId {
    Ocean,
    Coast,
    Polar,
    Desert,
    Volcanic,
    Forest,
}

impl BiomeId {
    pub const ALL: [Self; 6] = [
        Self::Ocean,
        Self::Coast,
        Self::Polar,
        Self::Desert,
        Self::Volcanic,
        Self::Forest,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ocean => "ocean",
            Self::Coast => "coast",
            Self::Polar => "polar",
            Self::Desert => "desert",
            Self::Volcanic => "volcanic",
            Self::Forest => "forest",
        }
    }
}
