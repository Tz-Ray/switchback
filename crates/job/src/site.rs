//! Reads what tools/site.py has written.

use road::plan::{Point, point};
use road::terrain::Terrain;
use serde::Deserialize;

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
    /// From the description and the heights
    pub fn read(about: &[u8], packed: &[u8]) -> Result<(Site, Terrain), String> {
        let site: Site = serde_json::from_slice(about).map_err(|e| e.to_string())?;
        if packed.len() != 2 * site.columns * site.rows || site.road.len() < 2 {
            return Err("the heights do not fit, or there is no road".into());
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
