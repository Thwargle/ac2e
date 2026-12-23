//! Drudges start directly in the landscape. gmCharGenResult::GetStartingPosition
//! (00601210) delegates to the chargen area's list, including when the client
//! sends zero for the default area.
use crate::{geometry::Geometry, movement::Placement};
use std::io;

pub const AREA: u32 = 0x40000009;
pub const SCENE: u32 = 0x40000068;
pub const WELCOME: u32 = 0x65fdd6b3;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid Drudge start list in 70000390",
    )
}

/// Package 1BD, list 65 and its three Position (5A) objects in the chargen
/// matrix. Follow the references in the supported archives without assuming
/// a fixed byte offset. Icefire moves two points and changes the third facing.
pub fn starts(matrix: &[u8]) -> io::Result<[Placement; 3]> {
    let words: Vec<_> = matrix
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let offset = words
        .windows(5)
        .position(|w| w == [0x44000100, 0, 0x01bd0000, 3, AREA])
        .ok_or_else(invalid)?;
    let area = words
        .get(offset..offset + 16 + 3 * 12)
        .ok_or_else(invalid)?;
    if area[7..12] != [0x10102, 0x44000100, 0, 0xffff0065, 3]
        || area[5] == 0
        || area[5] > u32::MAX - 4
        || area[12..16] != [area[5] + 1, area[5] + 2, area[5] + 3, 0]
        || area[6] != area[5] + 4
    {
        return Err(invalid());
    }
    let mut points = [Placement::HUMAN_START; 3];
    for (dest, row) in points.iter_mut().zip(area[16..].chunks_exact(12)) {
        let w = f32::from_bits(row[7]);
        let z = f32::from_bits(row[10]);
        if row[..3] != [0x44000100, 0, 0xffff005a]
            || row[8..10] != [0, 0]
            || row[11] != 0
            || !(0.999..=1.001).contains(&(w * w + z * z))
        {
            return Err(invalid());
        }
        let turns = (-z.atan2(w) / std::f32::consts::PI).rem_euclid(1.);
        *dest = Placement {
            cell: row[3],
            coordinates: std::array::from_fn(|i| f32::from_bits(row[4 + i])),
            heading: (turns * 255.).round() as u8,
        };
        if !dest.valid() || !(1..=64).contains(&(dest.cell & 0xffff)) {
            return Err(invalid());
        }
    }
    Ok(points)
}

pub fn landing(geometry: &mut Geometry, points: &[Placement; 3], id: u64) -> io::Result<Placement> {
    // The captures do not establish how the server chose a list index.
    // Rotate across new identities, skipping obstructed points.
    let first = (id.saturating_sub(1) % 3) as usize;
    for i in 0..3 {
        let origin = points[(first + i) % 3];
        if let Some(floor) = geometry.ground(origin, 1., 3.) {
            if floor.cell == origin.cell
                && geometry.dry_ground(floor)
                && geometry.body_fits(floor, 0.35, 2.)
            {
                return Ok(floor);
            }
        }
    }
    Err(io::Error::other("No walkable Drudge starting position"))
}

pub struct Intro {
    pub starts: [Placement; 3],
    pub story: std::sync::Arc<[u8]>,
}

impl Intro {
    pub fn load(portal: &mut crate::dat::Dat) -> io::Result<Self> {
        // Optional alternate placement source for a stock 7230 server paired
        // with a patched client. The server remains authoritative for physics.
        let matrix = match std::env::var_os("AC2E_DRUDGE_START_DATA").filter(|s| !s.is_empty()) {
            Some(dir) => crate::dat::Dat::open(std::path::Path::new(&dir).join("portal.dat"))?
                .read(0x70000390)?,
            None => portal.read(0x70000390)?,
        };
        Ok(Self {
            starts: starts(&matrix)?,
            story: crate::ui::drudge_story(&portal.read(0x70001a87)?)?.into(),
        })
    }
}

/// The captured Empyrean welcome uses an integer followed by StringInfo.
/// Drudges have a separate key in that same table.
pub fn welcome() -> Result<Vec<u8>, crate::world::WorldError> {
    let mut args = crate::script::integer(0);
    args.extend(crate::script::localized(0x25000cf0, WELCOME)?);
    crate::script::private_call(0x82120024, &args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_three_dat_placements_have_a_walkable_exit() {
        assert!(starts(&[]).is_err());
        for key in [
            "AC2_TEST_LEGIONS_PORTAL",
            "AC2_TEST_7230_PORTAL",
            "AC2_TEST_ICEFIRE_PORTAL",
        ] {
            let Some(path) = std::env::var_os(key) else {
                continue;
            };
            let path = std::path::Path::new(&path);
            let matrix = crate::dat::Dat::open(path.to_path_buf())
                .unwrap()
                .read(0x70000390)
                .unwrap();
            let points = starts(&matrix).unwrap();
            let expected = if key == "AC2_TEST_ICEFIRE_PORTAL" {
                [(0x66af0025, 213), (0x75b90031, 117), (0x8eb70014, 117)]
            } else {
                [(0x6db9000a, 223), (0x73bb0039, 96), (0x8eb70014, 213)]
            };
            let mut geometry = Geometry::open(path.parent().unwrap()).unwrap();
            for (i, (cell, heading)) in expected.into_iter().enumerate() {
                let p = landing(&mut geometry, &points, i as u64 + 1).unwrap();
                eprintln!("{key} Drudge {}: {p:?}", i + 1);
                assert_eq!((p.cell, p.heading), (cell, heading));
                assert!(
                    [[0.5, 0., 0.], [-0.5, 0., 0.], [0., 0.5, 0.], [0., -0.5, 0.]]
                        .into_iter()
                        .any(|delta| geometry
                            .walk_step(p, p.translated(delta).unwrap(), 0.35)
                            .is_some())
                );
            }
        }
    }
}
