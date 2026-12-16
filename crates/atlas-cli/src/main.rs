#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};
use atlas_core::{DeriveInfo, DerivedKeySet, RouteStop, VERSION, World, derive_keys};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

const VECTOR_PATH: &str = "test-vectors/v2.json";

#[derive(Debug, Parser)]
#[command(
    name = "atlas-cli",
    about = "Offline key derivation and conformance verification for Fractal Atlas v2"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Derive the canonical route, 256-bit entropy, and 24-word BIP-39 mnemonic.
    Derive {
        #[arg(long, default_value = "planet-mandelbrot")]
        universe: String,

        /// Comma-separated r.d.b.o stops, each index in 0–15 (e.g. "3.2.5.7,14.0.9.11").
        #[arg(long)]
        route: String,

        #[arg(long, default_value = "")]
        extra: String,
    },

    /// Generate the v2 conformance test vectors.
    GenerateVectors {
        #[arg(long, default_value = VECTOR_PATH)]
        out: PathBuf,
    },

    /// Verify the expected outputs in a v2 conformance suite.
    VerifyVectors {
        #[arg(long, default_value = VECTOR_PATH)]
        path: PathBuf,
    },
}

#[derive(Debug, Serialize, Deserialize)]
struct VectorSuite {
    spec_version: String,
    vectors: Vec<TestVector>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TestVector {
    name: String,
    universe_salt: String,
    route: Vec<RouteStop>,
    extra_passphrase: String,
    expected: DerivedKeySet,
}

fn parse_route(raw: &str) -> Result<Vec<RouteStop>> {
    let mut stops = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let nums: Vec<u8> = part
            .split('.')
            .map(|n| {
                n.parse::<u8>()
                    .with_context(|| format!("invalid slot number in '{part}'"))
            })
            .collect::<Result<_>>()?;
        let [r_idx, d_idx, b_idx, o_idx] = nums[..] else {
            bail!("expected 4 dot-separated indices r.d.b.o, got '{part}'");
        };
        stops.push(RouteStop {
            r_idx,
            d_idx,
            b_idx,
            o_idx,
        });
    }
    ensure!(!stops.is_empty(), "route must contain at least one stop");
    Ok(stops)
}

fn build_vectors() -> Result<VectorSuite> {
    let stop = RouteStop {
        r_idx: 3,
        d_idx: 2,
        b_idx: 5,
        o_idx: 7,
    };
    let home = World::new("home");
    let objects = home.objects(stop.r_idx, stop.d_idx, stop.b_idx)?;
    let family = objects[usize::from(stop.o_idx)].dna.family;
    let cousin = objects
        .iter()
        .find(|obj| obj.o_idx != stop.o_idx && obj.dna.family == family)
        .context("home reference anchor has no cousin")?;
    let cases = [
        ("reference_world_home", "home", vec![stop], ""),
        (
            "same_family_different_anchor",
            "home",
            vec![RouteStop {
                o_idx: cousin.o_idx,
                ..stop
            }],
            "",
        ),
        ("same_indices_secret_world", "secret", vec![stop], ""),
        (
            "three_stops_with_unicode_seed_and_extra",
            "  cafe\u{301}|snow  ",
            parse_route("0.11.4.15,15.6.12.3,1.9.4.0")?,
            "e\u{301}tage de neige",
        ),
    ];

    let mut vectors = Vec::with_capacity(cases.len());
    for (name, universe, route, extra) in cases {
        let expected = derive_keys(
            &World::new(universe),
            DeriveInfo {
                route: &route,
                extra_passphrase: extra,
            },
        )
        .with_context(|| format!("failed to derive vector '{name}'"))?;
        vectors.push(TestVector {
            name: name.to_owned(),
            universe_salt: universe.to_owned(),
            route,
            extra_passphrase: extra.to_owned(),
            expected,
        });
    }
    Ok(VectorSuite {
        spec_version: VERSION.to_owned(),
        vectors,
    })
}

fn serialize_suite(suite: &VectorSuite) -> Result<String> {
    Ok(format!("{}\n", serde_json::to_string_pretty(suite)?))
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Derive {
            universe,
            route,
            extra,
        } => {
            let derived = derive_keys(
                &World::new(&universe),
                DeriveInfo {
                    route: &parse_route(&route)?,
                    extra_passphrase: &extra,
                },
            )?;
            println!("{}", serde_json::to_string_pretty(&derived)?);
        }
        Command::GenerateVectors { out } => {
            let suite = build_vectors()?;
            if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            fs::write(&out, serialize_suite(&suite)?)
                .with_context(|| format!("failed writing {}", out.display()))?;
            println!(
                "Generated {} test vectors in {}",
                suite.vectors.len(),
                out.display()
            );
        }
        Command::VerifyVectors { path } => {
            let raw = fs::read_to_string(&path)
                .with_context(|| format!("failed reading {}", path.display()))?;
            let suite: VectorSuite = serde_json::from_str(&raw)?;
            ensure!(
                suite.spec_version == VERSION,
                "expected {VERSION}, got {}",
                suite.spec_version
            );
            ensure!(!suite.vectors.is_empty(), "conformance suite is empty");
            for vector in &suite.vectors {
                let actual = derive_keys(
                    &World::new(&vector.universe_salt),
                    DeriveInfo {
                        route: &vector.route,
                        extra_passphrase: &vector.extra_passphrase,
                    },
                )
                .with_context(|| format!("vector '{}' derivation failed", vector.name))?;
                ensure!(
                    actual == vector.expected,
                    "vector '{}' mismatch",
                    vector.name
                );
                println!("OK  {}", vector.name);
            }
            println!("All {} conformance vectors verified.", suite.vectors.len());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anyhow::Result;
    use bip39::{Language, Mnemonic};

    use super::{build_vectors, serialize_suite};

    #[test]
    fn v2_vectors_match_and_alternatives_are_valid_mnemonics() -> Result<()> {
        let suite = build_vectors()?;
        assert_eq!(
            serialize_suite(&suite)?,
            include_str!("../../../test-vectors/v2.json")
        );
        for vector in &suite.vectors {
            let mnemonic =
                Mnemonic::parse_in_normalized(Language::English, &vector.expected.bip39_passphrase)
                    .map_err(|error| anyhow::anyhow!("{error}"))?;
            let (entropy, length) = mnemonic.to_entropy_array();
            assert_eq!(mnemonic.word_count(), 24);
            assert_eq!(
                hex::encode(&entropy[..length]),
                vector.expected.raw_entropy_hex
            );
        }
        assert_eq!(suite.vectors[3].expected.spatial_bits, 48);
        let reference = &suite.vectors[0].expected;
        assert_eq!(reference.spatial_bits, 16);
        for alternative in &suite.vectors[1..3] {
            assert_ne!(
                reference.raw_entropy_hex,
                alternative.expected.raw_entropy_hex
            );
            assert_ne!(
                reference.memory_test_key_hex,
                alternative.expected.memory_test_key_hex
            );
        }
        Ok(())
    }
}
