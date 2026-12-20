//! Lossless decimation for an isolated, regularly tessellated planar decoration.
//! Integer coordinates, one material, affine UVs and a constant face normal.
use crate::report;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grid {
    schema_version: u32,
    role: String,
    material: u32,
    cells: usize,
    heights: Vec<i32>,
}

#[derive(Serialize)]
struct Mesh {
    positions: Vec<[i32; 3]>,
    uv: Vec<[f64; 2]>,
    triangles: Vec<[usize; 3]>,
}

impl Grid {
    fn validate(&self) -> Result<(), String> {
        let n = self.cells;
        if self.schema_version != 1
            || self.role != "isolated-static-decoration"
            || !(4..=256).contains(&n)
            || !n.is_power_of_two()
            || self.heights.len() != (n + 1) * (n + 1)
        {
            return Err("expected schema 1 isolated-static-decoration square grid, 4-256 power-of-two cells".into());
        }
        let z = i64::from(self.heights[0]);
        let dx = i64::from(self.heights[1]) - z;
        let dy = i64::from(self.heights[n + 1]) - z;
        for (i, &h) in self.heights.iter().enumerate() {
            if i64::from(h) != z + dx * (i % (n + 1)) as i64 + dy * (i / (n + 1)) as i64 {
                return Err("nonplanar grid would change the surface".into());
            }
        }
        Ok(())
    }

    fn mesh(&self, step: usize) -> Mesh {
        let n = self.cells;
        let stride = n / step + 1;
        let mut mesh = Mesh {
            positions: vec![],
            uv: vec![],
            triangles: vec![],
        };
        for y in (0..=n).step_by(step) {
            for x in (0..=n).step_by(step) {
                let i = mesh.positions.len();
                mesh.positions
                    .push([x as i32, y as i32, self.heights[y * (n + 1) + x]]);
                mesh.uv.push([x as f64 / n as f64, y as f64 / n as f64]);
                if x < n && y < n {
                    mesh.triangles
                        .extend([[i, i + 1, i + stride + 1], [i, i + stride + 1, i + stride]]);
                }
            }
        }
        mesh
    }
}

pub fn convert(input: &Path, output: &Path) -> Result<Value, String> {
    let grid: Grid = report::read(input, 1024 * 1024)?;
    grid.validate()?;
    let n = grid.cells;
    let summary = json!({"schema_version":1,"material":grid.material,"role":grid.role,
        "triangles":{"near":2*n*n,"medium":n*n/2,"far":2},
        "limitations":"Offline planar variants only. Validate transitions in the renderer."});
    report::save(
        output,
        &(&summary, grid.mesh(1), grid.mesh(2), grid.mesh(n)),
    )?;
    Ok(summary)
}

#[test]
fn keeps_corners_and_winding_rejects_relief() {
    let mut g = Grid {
        schema_version: 1,
        role: "isolated-static-decoration".into(),
        material: 1,
        cells: 4,
        heights: (0..25).collect(),
    };
    g.validate().unwrap();
    let far = g.mesh(4);
    assert_eq!(
        far.positions,
        [[0, 0, 0], [4, 0, 4], [0, 4, 20], [4, 4, 24]]
    );
    assert_eq!(far.uv[3], [1., 1.]);
    assert_eq!(far.triangles, [[0, 1, 3], [0, 3, 2]]);
    assert_eq!(g.mesh(2).triangles.len(), 8);
    g.heights[12] += 1;
    assert!(g.validate().is_err());
    g.role = "collision".into();
    g.heights[12] -= 1;
    assert!(g.validate().is_err());
}
