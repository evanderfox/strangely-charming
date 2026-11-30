use crate::{gateway as g, mines, regions, runic_sites, terrain, wind};
#[test]
fn four_dimension_addresses_are_reversible_at_borders_and_negative_coordinates() {
    let mut seen = std::collections::BTreeSet::new();
    for dim in g::DIMS {
        for x in [-29_999_999, -4096, -1, 0, 1, 4096, 29_999_999] {
            for z in [-29_999_999, -9, 0, 9, 29_999_999] {
                let a = g::encode(dim, x, z).unwrap();
                assert!(seen.insert(a));
                let p = g::decode(&a).unwrap();
                assert_eq!(p.dimension, dim);
                assert_eq!(p.pos, [x, 0, z]);
            }
        }
    }
    assert!(g::encode("missing:dimension", 0, 0).is_none());
    assert!(g::decode(&[25; 12]).is_none());
}
#[test]
fn retained_circles_have_at_least_500_blocks_of_horizontal_separation() {
    for seed in [42, -173, 7112026] {
        let mut sites = vec![];
        for a in -7..=7 {
            for b in -7..=7 {
                let (x, y, z, k) = terrain::circle(seed, a * 192 + 8, b * 192 + 8);
                if runic_sites::allowed(seed, x, z, k) {
                    sites.push([x, y, z]);
                }
            }
        }
        assert!(!sites.is_empty());
        for (i, p) in sites.iter().enumerate() {
            for q in &sites[i + 1..] {
                assert!(
                    (p[0] as i64 - q[0] as i64).pow(2) + (p[2] as i64 - q[2] as i64).pow(2)
                        >= 500 * 500,
                    "{p:?} and {q:?}"
                );
            }
        }
    }
}
#[test]
fn mine_galleries_cover_multiple_elevations_and_keep_reciprocal_links() {
    for salt in [42, 997, 75632] {
        let m = mines::Mine {
            x: 0,
            y: 45,
            z: 0,
            salt,
        };
        let heights: std::collections::BTreeSet<_> = (0..25).map(|i| m.node(i)[1]).collect();
        assert!(heights.len() >= 4);
        let graph = m.graph();
        for i in 0..25 {
            if graph[i] & 2 != 0 {
                assert!(i % 5 < 4);
                assert_ne!(graph[i + 1] & 8, 0);
            }
            if graph[i] & 4 != 0 {
                assert!(i < 20);
                assert_ne!(graph[i + 5] & 1, 0);
            }
        }
    }
}
#[test]
fn weather_is_continuous_and_stays_local() {
    for t in [0, 7199, 7200, 9600, 100000] {
        let a = wind::sample(t, 13., 50., 2);
        let b = wind::sample(t + 1, 13., 50., 2);
        assert!((a.vector[0] - b.vector[0]).abs() < 0.005);
        assert!((a.speed - b.speed).abs() < 0.02);
        for kind in [0, 1, 3, 4] {
            let w = wind::sample(t, 13., 50., kind);
            assert_eq!(w.sand, 0.);
            assert_eq!(w.thunder, 0.);
            assert!(w.speed > 0.);
        }
    }
    let a = wind::sample(3500, 0., 0., 2);
    assert!(a.sand > 0.9);
    assert!(wind::sample(7500, 0., 0., 2).thunder > 0.9);
    let _ = regions::NAMES;
}

#[test]
fn independent_pearl_research_has_exact_weights_and_known_runes_cannot_farm_knowledge() {
    let histogram = |known, rune| {
        let mut counts = [0; 9];
        for roll in 0..100 {
            counts[crate::experimentation::outcome(known, rune, roll) as usize] += 1;
        }
        counts
    };
    assert_eq!(histogram(false, false), [25, 10, 25, 15, 0, 5, 5, 10, 5]);
    assert_eq!(histogram(false, true), [0, 0, 18, 80, 2, 0, 0, 0, 0]);
    assert_eq!(histogram(true, false), [25, 0, 75, 0, 0, 0, 0, 0, 0]);
    assert_eq!(histogram(true, true), [0, 0, 100, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn feature_config_accepts_comments_and_rejects_invalid_frequency() {
    let c=crate::config::parse_game("# Original defaults remain for omitted keys\nrune_circle_frequency = 50 # new chunks\npearl_research = false").unwrap();
    assert_eq!(c.rune_circle_frequency, 50);
    assert!(!c.pearl_research);
    assert!(c.loremaster_quests);
    assert!(crate::config::parse_game("rune_circle_frequency = 101").is_err());
    assert!(crate::config::parse_game("pearl_research = perhaps").is_err());
}

#[test]
fn briar_vaults_share_accepted_circle_anchors_and_chunk_boundaries() {
    use crate::landmarks::{self, Kind};
    for seed in [42, -173, 7112026] {
        let vaults = landmarks::vaults_near(seed, 0, 0, 1800);
        assert!(!vaults.is_empty(), "seed {seed} has no vaults in sample");
        for site in &vaults {
            let [x, y, z] = site.center;
            assert_eq!(site.kind, Kind::Vault);
            assert_eq!(y, 18);
            let (cx, _, cz, rank) = terrain::circle(seed, x, z);
            assert_eq!([x, z], [cx, cz]);
            assert_eq!(regions::at(seed, x, z), 0);
            assert!(runic_sites::allowed(seed, x, z, rank));
            // Neighboring chunks and a player approaching across a district edge
            // must see the same anchor, not a second independently selected vault.
            for (dx, dz) in [(-32, 0), (32, 0), (0, -32), (0, 32)] {
                assert!(landmarks::vaults_near(seed, x + dx, z + dz, 54)
                    .iter().any(|v| v.center == site.center));
            }
        }
        for gx in -8..=8 {
            for gz in -8..=8 {
                let (x, _, z, rank) = terrain::circle(seed, gx * 192 + 8, gz * 192 + 8);
                let present = vaults.iter().any(|v| v.center == [x, 18, z]);
                if x.abs() <= 1800 && z.abs() <= 1800 {
                    assert_eq!(present, regions::at(seed, x, z) == 0
                        && runic_sites::allowed(seed, x, z, rank));
                }
            }
        }
        if let Some(site) = landmarks::destination(Kind::Vault, seed, 30, 31) {
            let [x, _, z] = site.center;
            assert!(landmarks::vaults_near(seed, x, z, 0)
                .iter().any(|v| v.center == site.center));
        }
    }
}
