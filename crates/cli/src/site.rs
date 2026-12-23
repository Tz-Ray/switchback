//! Reads what tools/site.py has written.

use road::plan::{Point, point};
use road::terrain::Terrain;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
pub struct Site {
    pub title: String,
    pub about: String,
    pub epsg: u32,
    pub speed: u32,
    pub icy: bool,
    corner: [f64; 2],
    cell: f64,
    columns: usize,
    rows: usize,
    lowest: f64,
    unit: f64,
    road: Vec<[f64; 2]>,
}

impl Site {
    pub fn read(path: &Path) -> Result<(Site, Terrain), String> {
        let bytes = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        let site: Site = serde_json::from_slice(&bytes(path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        let packed = bytes(&path.with_extension("bin"))?;
        if packed.len() != 2 * site.columns * site.rows || site.road.len() < 2 {
            return Err(format!("{}: the heights do not fit, or there is no road", path.display()));
        }
        let height = |b: &[u8]| (site.lowest + site.unit * f64::from(u16::from_le_bytes([b[0], b[1]]))) as f32;
        let terrain = Terrain {
            corner: point(site.corner[0], site.corner[1]),
            cell: site.cell,
            columns: site.columns,
            rows: site.rows,
            heights: packed.chunks(2).map(height).collect(),
        };
        Ok((site, terrain))
    }

    /// The road that is there today
    pub fn road(&self) -> Vec<Point> {
        self.road.iter().map(|p| point(p[0], p[1])).collect()
    }
}
