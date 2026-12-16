#![forbid(unsafe_code)]

pub mod carto;
pub mod catalog;
pub mod crypto;
pub mod error;
pub mod mandelbrot;
pub mod prng;
pub mod topology;
pub mod visual;
pub mod world;

pub use carto::{
    ContourSegment, Footprint, GlobeTerrain, Level3MapGeom, Level3MapInfo, PeriodicTerrain,
    PeriodicTerrainInfo, RouteEdge, TerrainBuffer, TerrainRequest, VoronoiZoneGeom,
    extract_contours, generate_level2_routes, generate_level3_map, point_in_polygon,
    render_fractal_terrain,
};
pub use catalog::BiomeId;
pub use crypto::{
    BITS_PER_STOP, DeriveInfo, DerivedKeySet, RouteStop, VERSION, canonical_route, derive_keys,
};
pub use error::AtlasError;
pub use visual::{
    Family, GroundFamily, Hsl, NeighborhoodFamily, OrbitalFamily, RegionalFamily, Scale, VisualDna,
};
pub use world::{
    L1_COUNT, L2_COUNT, L3_COUNT, L4_COUNT, PlacedDistrict, PlacedLand, PlacedObject, PlacedZone,
    World,
};
