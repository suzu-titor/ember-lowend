//! Ember Forge lab tool for SuperTuxKart 1.5 track assets. Standard library only.
//!
//! Build outside benchmarks: `rustc --edition 2024 -O tools/forge/forge.rs -o target/forge.exe`
//! Test: `rustc --edition 2024 --test tools/forge/forge.rs -o target/forge-test.exe && target/forge-test.exe`
//!
//! Read-only on inputs. Writes only new files in a new output directory.
//! SPM layout follows src/graphics/sp_mesh_loader.cpp at tag 1.5.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_SPM: u64 = 64 << 20;
const MAX_XML: u64 = 16 << 20;

const USAGE: &str = "usage:
  forge inventory TRACK_DIR OUT.json
  forge simplify SOURCE.spm NEW_DIR [--grid 4-256]
  forge thin SOURCE.spm NEW_DIR [--keep-every 2-8]
  forge lod LAST_LEVEL.spm LEVELS [SCALE_X SCALE_Y SCALE_Z [LOD_MULTIPLIER]]
  forge diff ORIGINAL_DIR DEV_DIR";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["inventory", track, out] => inventory(Path::new(track), Path::new(out)),
        ["simplify", src, dir] => simplify_cmd(Path::new(src), Path::new(dir), Method::Cluster(24)),
        ["simplify", src, dir, "--grid", n] => match n.parse() {
            Ok(n) if (4..=256).contains(&n) => {
                simplify_cmd(Path::new(src), Path::new(dir), Method::Cluster(n))
            }
            _ => Err("grid must be 4-256".into()),
        },
        ["thin", src, dir] => simplify_cmd(Path::new(src), Path::new(dir), Method::Thin(3)),
        ["thin", src, dir, "--keep-every", n] => match n.parse() {
            Ok(n) if (2..=8).contains(&n) => {
                simplify_cmd(Path::new(src), Path::new(dir), Method::Thin(n))
            }
            _ => Err("keep-every must be 2-8".into()),
        },
        ["diff", a, b] => diff(Path::new(a), Path::new(b)),
        ["lod", m, n, ref rest @ ..] if matches!(rest.len(), 0 | 3 | 4) => {
            let nums: Result<Vec<f32>, _> = rest.iter().map(|s| s.parse::<f32>()).collect();
            match (n.parse::<usize>(), nums) {
                (Ok(n), Ok(v)) if (1..=8).contains(&n) => {
                    let scale = if v.len() >= 3 {
                        [v[0], v[1], v[2]]
                    } else {
                        [1.0; 3]
                    };
                    lod_cmd(Path::new(m), n, scale, v.get(3).copied().unwrap_or(1.0))
                }
                _ => Err("LEVELS must be 1-8 and scale/multiplier numeric".into()),
            }
        }
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("forge: {e}");
            std::process::exit(2);
        }
    }
}

fn check_path(path: &Path) -> Result<(), String> {
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    for p in absolute.ancestors() {
        let meta = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err("reparse point refused".into());
            }
        }
        if meta.is_symlink() {
            return Err("symbolic link refused".into());
        }
    }
    Ok(())
}

fn new_file(path: &Path, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    check_path(path.parent().ok_or("missing output parent")?)?;
    fs::File::create_new(path)
        .and_then(|mut f| f.write_all(data))
        .map_err(|e| e.to_string())
}

fn local_name(name: &str) -> bool {
    !name.is_empty() && !matches!(name, "." | "..") && !name.contains(['/', '\\', ':'])
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    check_path(path)?;
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{}: not a regular file", path.display()));
    }
    if meta.len() > limit {
        return Err(format!("{}: larger than {limit} bytes", path.display()));
    }
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// FNV-1a 64. Change detection only, not a security hash.
fn fnv(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// ---------------------------------------------------------------- SPM

#[derive(Clone, Debug, PartialEq)]
struct Buffer {
    material: u16,
    /// Raw vertex records, preserved byte for byte.
    vertices: Vec<Vec<u8>>,
    indices: Vec<u16>,
}

#[derive(Clone, Debug)]
struct Spm {
    kind: u8,
    flags: u8,
    bbox_raw: [u8; 24],
    /// (texture 1, texture 2), raw bytes.
    materials: Vec<(Vec<u8>, Vec<u8>)>,
    groups: Vec<Vec<Buffer>>,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len());
        let end = end.ok_or_else(|| format!("truncated at byte {}", self.at))?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
}

const SPMN: u8 = 2;

impl Spm {
    fn kind_name(&self) -> &'static str {
        match self.kind {
            0 => "SPMS",
            1 => "SPMA",
            _ => "SPMN",
        }
    }

    fn parse(b: &[u8]) -> Result<Spm, String> {
        let mut r = Reader { b, at: 0 };
        if r.take(2)? != b"SP" {
            return Err("not an SPM file".into());
        }
        let byte = r.u8()?;
        if byte >> 3 != 1 {
            return Err(format!("unsupported SPM version {}", byte >> 3));
        }
        let kind = byte & !0x08;
        let flags = r.u8()?;
        let bbox_raw: [u8; 24] = r.take(24)?.try_into().unwrap();
        let mut materials = Vec::new();
        for _ in 0..r.u16()? {
            let n = r.u8()? as usize;
            let t1 = r.take(n)?.to_vec();
            let n = r.u8()? as usize;
            let t2 = r.take(n)?.to_vec();
            materials.push((t1, t2));
        }
        let mut spm = Spm {
            kind,
            flags,
            bbox_raw,
            materials,
            groups: vec![],
        };
        if kind == 0 {
            return Err("space-partitioned SPMS is unsupported by STK".into());
        }
        let (normal, vcolor, tangent) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
        for _ in 0..r.u16()? {
            let mut group = Vec::new();
            for _ in 0..r.u16()? {
                let vc = r.u32()? as usize;
                let ic = r.u32()? as usize;
                let material = r.u16()?;
                let Some((t1, t2)) = spm.materials.get(material as usize) else {
                    return Err("material index out of range".into());
                };
                if vc == 0 || ic == 0 || vc > 65535 || ic % 3 != 0 {
                    return Err("invalid buffer counts".into());
                }
                let (uv1, uv2) = (!t1.is_empty(), !t2.is_empty());
                let mut vertices = Vec::with_capacity(vc);
                for _ in 0..vc {
                    let start = r.at;
                    r.take(12 + if normal { 4 } else { 0 })?;
                    if vcolor && r.u8()? != 128 {
                        r.take(3)?;
                    }
                    if uv1 {
                        r.take(4 + if uv2 { 4 } else { 0 } + if tangent { 4 } else { 0 })?;
                    }
                    if kind == 1 {
                        r.take(16)?;
                    }
                    vertices.push(b[start..r.at].to_vec());
                }
                let mut indices = Vec::with_capacity(ic);
                for _ in 0..ic {
                    let i = if vc > 255 {
                        r.u16()?
                    } else {
                        u16::from(r.u8()?)
                    };
                    if i as usize >= vc {
                        return Err("index out of range".into());
                    }
                    indices.push(i);
                }
                group.push(Buffer {
                    material,
                    vertices,
                    indices,
                });
            }
            spm.groups.push(group);
        }
        // Armatures follow for SPMA. Static meshes must end here.
        if kind == SPMN && r.at != b.len() {
            return Err(format!("{} unexpected trailing bytes", b.len() - r.at));
        }
        Ok(spm)
    }

    fn write(&self) -> Vec<u8> {
        assert_eq!(self.kind, SPMN, "only static meshes are written");
        let mut o = b"SP".to_vec();
        o.push(0x08 | self.kind);
        o.push(self.flags);
        o.extend(self.bbox_raw);
        o.extend((self.materials.len() as u16).to_le_bytes());
        for (a, b) in &self.materials {
            o.push(a.len() as u8);
            o.extend(a);
            o.push(b.len() as u8);
            o.extend(b);
        }
        o.extend((self.groups.len() as u16).to_le_bytes());
        for g in &self.groups {
            o.extend((g.len() as u16).to_le_bytes());
            for buf in g {
                o.extend((buf.vertices.len() as u32).to_le_bytes());
                o.extend((buf.indices.len() as u32).to_le_bytes());
                o.extend(buf.material.to_le_bytes());
                buf.vertices.iter().for_each(|v| o.extend(v));
                for &i in &buf.indices {
                    if buf.vertices.len() > 255 {
                        o.extend(i.to_le_bytes());
                    } else {
                        o.push(i as u8);
                    }
                }
            }
        }
        o
    }

    fn buffers(&self) -> impl Iterator<Item = &Buffer> {
        self.groups.iter().flatten()
    }
    fn triangles(&self) -> usize {
        self.buffers().map(|b| b.indices.len() / 3).sum()
    }
    fn vertex_count(&self) -> usize {
        self.buffers().map(|b| b.vertices.len()).sum()
    }
    fn bbox(&self) -> [[f32; 3]; 2] {
        let mut bb = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
        for v in self.buffers().flat_map(|b| &b.vertices) {
            let p = pos(v);
            for k in 0..3 {
                bb[0][k] = bb[0][k].min(p[k]);
                bb[1][k] = bb[1][k].max(p[k]);
            }
        }
        bb
    }
    fn textures(&self) -> Vec<String> {
        let mut t: Vec<String> = (self.materials.iter())
            .flat_map(|(a, b)| [a, b])
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        t.sort();
        t.dedup();
        t
    }
}

fn pos(v: &[u8]) -> [f32; 3] {
    std::array::from_fn(|k| f32::from_le_bytes(v[4 * k..4 * k + 4].try_into().unwrap()))
}

fn half(h: u16) -> f32 {
    let (s, e, m) = (h >> 15, (h >> 10) & 0x1f, f32::from(h & 0x3ff));
    let v = match e {
        0 => m * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + m / 1024.0) * 2f32.powi(i32::from(e) - 15),
    };
    if s == 1 { -v } else { v }
}

/// Offset of UV1 inside a vertex record, if the material has one.
fn uv_offset(spm: &Spm, b: &Buffer, v: &[u8]) -> Option<usize> {
    if spm.materials[b.material as usize].0.is_empty() {
        return None;
    }
    let mut at = 12 + if spm.flags & 1 != 0 { 4 } else { 0 };
    if spm.flags & 2 != 0 {
        at += if v[at] == 128 { 1 } else { 4 };
    }
    Some(at)
}

// --------------------------------------------------- vertex clustering LOD

struct Simplified {
    spm: Spm,
    kept_buffers: usize,
}

/// Rossignac-Borrel vertex clustering inside each material buffer.
/// Kept vertices retain their original records, so normals, colors, UVs and
/// tangents are exact copies. Vertices on a face of the mesh bounding box are
/// never merged; the caller refuses output whose box changed, because STK
/// derives LOD distances from the last level's box. UV1 is binned
/// so distant UV islands across seams are not merged.
fn simplify(src: &Spm, grid: usize) -> Simplified {
    let bb = src.bbox();
    let extent = (0..3).map(|k| bb[1][k] - bb[0][k]).fold(0f32, f32::max);
    let cell = if extent > 0.0 {
        extent / grid as f32
    } else {
        1.0
    };
    let mut out = src.clone();
    let mut kept_buffers = 0;
    for (gi, g) in src.groups.iter().enumerate() {
        for (bi, b) in g.iter().enumerate() {
            let mut cluster_of = vec![0usize; b.vertices.len()];
            let mut keys: HashMap<(i64, i64, i64, i32, i32, usize), usize> = HashMap::new();
            let mut members: Vec<Vec<usize>> = vec![];
            for (i, v) in b.vertices.iter().enumerate() {
                let p = pos(v);
                let on_box =
                    (0..3).any(|k| bb[1][k] > bb[0][k] && (p[k] == bb[0][k] || p[k] == bb[1][k]));
                let c: [i64; 3] =
                    std::array::from_fn(|k| ((p[k] - bb[0][k]) / cell).floor() as i64);
                let (mut u0, mut u1) = (0, 0);
                if let Some(at) = uv_offset(src, b, v) {
                    let u = |o: usize| half(u16::from_le_bytes([v[at + o], v[at + o + 1]]));
                    (u0, u1) = ((u(0) * 8.0).floor() as i32, (u(2) * 8.0).floor() as i32);
                }
                let unique = if on_box || !p.iter().all(|x| x.is_finite()) {
                    i + 1
                } else {
                    0
                };
                let id = *keys
                    .entry((c[0], c[1], c[2], u0, u1, unique))
                    .or_insert_with(|| {
                        members.push(vec![]);
                        members.len() - 1
                    });
                members[id].push(i);
                cluster_of[i] = id;
            }
            // Representative: the member nearest the cluster mean.
            let rep: Vec<usize> = (members.iter())
                .map(|m| {
                    let ps: Vec<[f32; 3]> = m.iter().map(|&i| pos(&b.vertices[i])).collect();
                    let mean: [f32; 3] = std::array::from_fn(|k| {
                        ps.iter().map(|p| p[k]).sum::<f32>() / ps.len() as f32
                    });
                    let d = |p: &[f32; 3]| (0..3).map(|k| (p[k] - mean[k]).powi(2)).sum::<f32>();
                    let best = (0..m.len())
                        .min_by(|&x, &y| d(&ps[x]).total_cmp(&d(&ps[y])))
                        .unwrap();
                    m[best]
                })
                .collect();
            let mut new_index: HashMap<usize, u16> = HashMap::new();
            let mut nb = Buffer {
                material: b.material,
                vertices: vec![],
                indices: vec![],
            };
            let mut seen = HashSet::new();
            for t in b.indices.chunks_exact(3) {
                let r: [usize; 3] = std::array::from_fn(|k| rep[cluster_of[t[k] as usize]]);
                if r[0] == r[1] || r[1] == r[2] || r[0] == r[2] {
                    continue;
                }
                // Same triangle with the same winding, rotated, is a duplicate.
                let m = (0..3).min_by_key(|&k| r[k]).unwrap();
                if !seen.insert([r[m], r[(m + 1) % 3], r[(m + 2) % 3]]) {
                    continue;
                }
                for i in r {
                    let n = *new_index.entry(i).or_insert_with(|| {
                        nb.vertices.push(b.vertices[i].clone());
                        (nb.vertices.len() - 1) as u16
                    });
                    nb.indices.push(n);
                }
            }
            if nb.indices.is_empty() || nb.indices.len() >= b.indices.len() {
                kept_buffers += 1; // STK asserts non-empty buffers; keep the original.
            } else {
                out.groups[gi][bi] = nb;
            }
        }
    }
    Simplified {
        spm: out,
        kept_buffers,
    }
}

#[derive(Clone, Copy)]
enum Method {
    Cluster(usize),
    Thin(usize),
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Foliage far level: drop whole connected cards, keep every Nth.
/// Triangles are connected through shared indices or identical positions.
/// Cards touching a face of the mesh box are always kept. Surviving cards
/// keep their exact vertex records, so alpha-test coverage per card is
/// unchanged; overall density and overdraw fall.
fn thin(src: &Spm, keep_every: usize) -> Simplified {
    let bb = src.bbox();
    let mut out = src.clone();
    let mut kept_buffers = 0;
    for (gi, g) in src.groups.iter().enumerate() {
        for (bi, b) in g.iter().enumerate() {
            let n = b.vertices.len();
            let mut parent: Vec<usize> = (0..n).collect();
            let mut by_pos: HashMap<&[u8], usize> = HashMap::new();
            for (i, v) in b.vertices.iter().enumerate() {
                let j = *by_pos.entry(&v[..12]).or_insert(i);
                let (a, c) = (find(&mut parent, i), find(&mut parent, j));
                parent[a] = c;
            }
            for t in b.indices.chunks_exact(3) {
                for k in 1..3 {
                    let (a, c) = (
                        find(&mut parent, t[0] as usize),
                        find(&mut parent, t[k] as usize),
                    );
                    parent[a] = c;
                }
            }
            let mut order: HashMap<usize, usize> = HashMap::new();
            let mut pinned = HashSet::new();
            for (i, v) in b.vertices.iter().enumerate() {
                let r = find(&mut parent, i);
                let next = order.len();
                order.entry(r).or_insert(next);
                let p = pos(v);
                if (0..3).any(|k| bb[1][k] > bb[0][k] && (p[k] == bb[0][k] || p[k] == bb[1][k])) {
                    pinned.insert(r);
                }
            }
            let mut nb = Buffer {
                material: b.material,
                vertices: vec![],
                indices: vec![],
            };
            let mut new_index: HashMap<u16, u16> = HashMap::new();
            for t in b.indices.chunks_exact(3) {
                let r = find(&mut parent, t[0] as usize);
                if order[&r] % keep_every != 0 && !pinned.contains(&r) {
                    continue;
                }
                for &i in t {
                    let n = *new_index.entry(i).or_insert_with(|| {
                        nb.vertices.push(b.vertices[i as usize].clone());
                        (nb.vertices.len() - 1) as u16
                    });
                    nb.indices.push(n);
                }
            }
            if nb.indices.is_empty() || nb.indices.len() >= b.indices.len() {
                kept_buffers += 1;
            } else {
                out.groups[gi][bi] = nb;
            }
        }
    }
    Simplified {
        spm: out,
        kept_buffers,
    }
}

fn simplify_cmd(src: &Path, dir: &Path, method: Method) -> Result<String, String> {
    if dir.exists() {
        return Err(format!("{} exists; choose a new directory", dir.display()));
    }
    let bytes = read_limited(src, MAX_SPM)?;
    let spm = Spm::parse(&bytes)?;
    if spm.kind != SPMN {
        return Err(format!(
            "{} meshes are refused (skinned or partitioned)",
            spm.kind_name()
        ));
    }
    let (s, desc, param) = match method {
        Method::Cluster(g) => (
            simplify(&spm, g),
            "vertex clustering per material buffer, box-face vertices pinned, UV1 binned 8x8",
            format!("\"grid\":{g}"),
        ),
        Method::Thin(k) => (
            thin(&spm, k),
            "whole-card thinning per material buffer, box-touching cards pinned",
            format!("\"keep_every\":{k}"),
        ),
    };
    let out = s.spm.write();
    // Round-trip and invariants before anything is written.
    let back = Spm::parse(&out)?;
    if back.bbox() != spm.bbox() {
        return Err("bounding box changed; refusing".into());
    }
    if back.materials != spm.materials || back.groups.len() != spm.groups.len() {
        return Err("material table or group layout changed; refusing".into());
    }
    let name = src.file_name().ok_or("source has no file name")?;
    let (t0, t1) = (spm.triangles(), back.triangles());
    let mut report = String::new();
    let _ = write!(
        report,
        "{{\"schema_version\":1,\"tool\":\"forge\",\"method\":{},{param},\
\"source\":{},\"source_bytes\":{},\"source_fnv1a64\":{},\"output\":{},\"output_bytes\":{},\"output_fnv1a64\":{},\
\"triangles\":[{t0},{t1}],\"vertices\":[{},{}],\"buffers_unchanged\":{},\"bbox_preserved\":true,\
\"limitations\":\"Far-level candidate only. Normals are copied, not recomputed. Check silhouettes, alpha cutouts and LOD transitions in motion. Triangle reduction alone is not a performance result.\"}}",
        esc(desc),
        esc(&src.display().to_string()),
        bytes.len(),
        esc(&fnv(&bytes)),
        esc(&name.to_string_lossy()),
        out.len(),
        esc(&fnv(&out)),
        spm.vertex_count(),
        back.vertex_count(),
        s.kept_buffers,
    );
    check_path(dir.parent().ok_or("missing output parent")?)?;
    fs::create_dir(dir).map_err(|e| e.to_string())?;
    new_file(&dir.join(name), &out)?;
    new_file(&dir.join("forge-manifest.json"), report.as_bytes())?;
    Ok(report)
}

// ----------------------------------------------------------- scene.xml

#[derive(Debug)]
struct Tag {
    name: String,
    attrs: BTreeMap<String, String>,
    in_lod: bool,
}

/// Minimal scanner for STK's machine-written XML. Comments are skipped.
fn tags(xml: &str) -> Vec<Tag> {
    let mut out = vec![];
    let (mut depth, mut lod_depth) = (0usize, None::<usize>);
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        if let Some(r) = rest.strip_prefix("!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        let body = &rest[..gt];
        rest = &rest[gt + 1..];
        if body.starts_with('?') || body.starts_with('!') {
            continue;
        }
        if let Some(name) = body.strip_prefix('/') {
            depth = depth.saturating_sub(1);
            if name.trim() == "lod" && lod_depth == Some(depth) {
                lod_depth = None;
            }
            continue;
        }
        let self_closing = body.ends_with('/');
        let body = body.trim_end_matches('/');
        let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
        let name = body[..name_end].to_string();
        let mut attrs = BTreeMap::new();
        let mut a = &body[name_end..];
        while let Some(eq) = a.find('=') {
            let key = a[..eq].trim().to_string();
            let v = a[eq + 1..].trim_start();
            let Some(q) = v.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                break;
            };
            let Some(end) = v[1..].find(q) else { break };
            attrs.insert(key, v[1..1 + end].to_string());
            a = &v[end + 2..];
        }
        let in_lod = lod_depth.is_some();
        if name == "lod" && !self_closing && lod_depth.is_none() {
            lod_depth = Some(depth);
        }
        out.push(Tag {
            name,
            attrs,
            in_lod,
        });
        if !self_closing {
            depth += 1;
        }
    }
    out
}

fn truthy(v: Option<&String>) -> bool {
    matches!(
        v.map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("y" | "yes" | "true" | "1")
    )
}

struct ModelInfo {
    triangles: usize,
    vertices: usize,
    buffers: usize,
    kind: &'static str,
    textures: Vec<String>,
    bbox: [[f32; 3]; 2],
}

fn inventory(track: &Path, out: &Path) -> Result<String, String> {
    if out.exists() {
        return Err(format!("{} exists", out.display()));
    }
    let track_xml =
        String::from_utf8_lossy(&read_limited(&track.join("track.xml"), MAX_XML)?).into_owned();
    let scenes: Vec<String> = tags(&track_xml)
        .into_iter()
        .filter_map(|t| t.attrs.get("scene").cloned())
        .chain(["scene.xml".to_string()])
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let scene_name = scenes.first().cloned().unwrap_or_default();
    if !local_name(&scene_name) {
        return Err("nonlocal scene".into());
    }
    let scene =
        String::from_utf8_lossy(&read_limited(&track.join(&scene_name), MAX_XML)?).into_owned();
    let all = tags(&scene);

    // LOD definitions: (group -> [(model, lod_distance, skeletal)]) in file order.
    let mut groups: BTreeMap<String, Vec<(String, String, bool)>> = BTreeMap::new();
    // Placements: model or lod group -> (count, lod?, physics_only, element names, interactions)
    let mut placements: BTreeMap<String, (usize, bool, usize, BTreeMap<String, usize>)> =
        BTreeMap::new();
    let mut models: BTreeMap<String, Option<ModelInfo>> = BTreeMap::new();
    let mut parse_errors = BTreeMap::new();
    for t in &all {
        if t.in_lod {
            if let (Some(m), Some(g)) = (t.attrs.get("model"), t.attrs.get("lod_group")) {
                groups.entry(g.clone()).or_default().push((
                    m.clone(),
                    t.attrs.get("lod_distance").cloned().unwrap_or_default(),
                    truthy(t.attrs.get("skeletal-animation")),
                ));
                models.entry(m.clone()).or_insert(None);
            }
            continue;
        }
        let lod = truthy(t.attrs.get("lod_instance"));
        let key = if lod {
            t.attrs.get("lod_group")
        } else {
            t.attrs.get("model")
        };
        let Some(key) = key else { continue };
        if t.name == "track" {
            continue;
        }
        let e = placements.entry(key.clone()).or_default();
        e.0 += 1;
        e.1 = lod;
        if t.attrs.get("interaction").map(String::as_str) == Some("physics-only") {
            e.2 += 1;
        }
        let kind = format!(
            "{}:{}",
            t.name,
            t.attrs.get("type").map_or("-", String::as_str)
        );
        *e.3.entry(kind).or_default() += 1;
        if !lod {
            models.entry(key.clone()).or_insert(None);
        }
    }
    let main_model = all
        .iter()
        .find(|t| t.name == "track")
        .and_then(|t| t.attrs.get("model").cloned());
    if let Some(m) = &main_model {
        models.entry(m.clone()).or_insert(None);
    }
    for (name, info) in models.iter_mut() {
        if !local_name(name) {
            return Err("nonlocal model".into());
        }
        let path = track.join(name);
        if !name.ends_with(".spm") {
            parse_errors.insert(
                name.clone(),
                "not an .spm (b3d/library/other); skipped".to_string(),
            );
            continue;
        }
        match read_limited(&path, MAX_SPM).and_then(|b| Spm::parse(&b)) {
            Ok(s) => {
                *info = Some(ModelInfo {
                    triangles: s.triangles(),
                    vertices: s.vertex_count(),
                    buffers: s.buffers().count(),
                    kind: s.kind_name(),
                    textures: s.textures(),
                    bbox: s.bbox(),
                })
            }
            Err(e) => {
                parse_errors.insert(name.clone(), e);
            }
        }
    }
    let tri = |m: &str| models.get(m).and_then(|i| i.as_ref()).map(|i| i.triangles);

    // Candidates: the last level of a LOD group with static, non-skeletal levels.
    let mut candidates = vec![];
    for (g, levels) in &groups {
        let Some((count, _, physics, kinds)) = placements.get(g) else {
            continue;
        };
        let Some((last, _, skel)) = levels.last() else {
            continue;
        };
        let static_mesh = models
            .get(last)
            .and_then(|i| i.as_ref())
            .is_some_and(|i| i.kind == "SPMN");
        let static_only = kinds
            .keys()
            .all(|k| k == "static-object:-" || k == "object:static");
        if levels.len() < 2 || *skel || *physics > 0 || !static_mesh || !static_only {
            continue;
        }
        let t = tri(last).unwrap_or(0);
        candidates.push((count * t, g.clone(), last.clone(), *count, t, levels.len()));
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

    let mut j = String::from("{\"schema_version\":1,\"tool\":\"forge inventory\",");
    let _ = write!(
        j,
        "\"track_dir\":{},\"scene\":{},\"main_model\":{},",
        esc(&track.display().to_string()),
        esc(&scene_name),
        main_model.as_deref().map_or("null".into(), esc)
    );
    let _ = write!(
        j,
        "\"main_model_triangles\":{},",
        main_model
            .as_deref()
            .and_then(tri)
            .map_or("null".into(), |t| t.to_string())
    );
    j.push_str("\"lod_groups\":[");
    for (i, (g, levels)) in groups.iter().enumerate() {
        let n = placements.get(g).map_or(0, |p| p.0);
        let lv: Vec<String> = (levels.iter())
            .map(|(m, d, s)| {
                format!(
                    "{{\"model\":{},\"lod_distance\":{},\"skeletal\":{s},\"triangles\":{}}}",
                    esc(m),
                    esc(d),
                    tri(m).map_or("null".into(), |t| t.to_string())
                )
            })
            .collect();
        let _ = write!(
            j,
            "{}{{\"group\":{},\"instances\":{n},\"levels\":[{}]}}",
            if i > 0 { "," } else { "" },
            esc(g),
            lv.join(",")
        );
    }
    j.push_str("],\"placements\":[");
    let mut rows: Vec<_> = placements.iter().collect();
    rows.sort_by_key(|(k, p)| (std::cmp::Reverse(p.0), (*k).clone()));
    for (i, (k, (n, lod, phys, kinds))) in rows.iter().enumerate() {
        let k_json: Vec<String> = kinds
            .iter()
            .map(|(a, b)| format!("{}:{b}", esc(a)))
            .collect();
        let t = if *lod { None } else { tri(k) };
        let _ = write!(
            j,
            "{}{{\"key\":{},\"count\":{n},\"lod_instance\":{lod},\"physics_only\":{phys},\"elements\":{{{}}},\"triangles_each\":{}}}",
            if i > 0 { "," } else { "" },
            esc(k),
            k_json.join(","),
            t.map_or("null".into(), |t| t.to_string())
        );
    }
    j.push_str("],\"models\":{");
    let mut first = true;
    for (name, info) in &models {
        let Some(i) = info else { continue };
        let tex: Vec<String> = i.textures.iter().map(|t| esc(t)).collect();
        let _ = write!(
            j,
            "{}{}:{{\"kind\":\"{}\",\"triangles\":{},\"vertices\":{},\"buffers\":{},\"bbox\":{:?},\"textures\":[{}]}}",
            if first { "" } else { "," },
            esc(name),
            i.kind,
            i.triangles,
            i.vertices,
            i.buffers,
            i.bbox,
            tex.join(",")
        );
        first = false;
    }
    j.push_str("},\"skipped\":{");
    let sk: Vec<String> = parse_errors
        .iter()
        .map(|(k, v)| format!("{}:{}", esc(k), esc(v)))
        .collect();
    j.push_str(&sk.join(","));
    j.push_str("},\"far_level_candidates\":[");
    let c: Vec<String> = (candidates.iter().take(15))
        .map(|(score, g, m, n, t, l)| format!("{{\"group\":{},\"far_model\":{},\"instances\":{n},\"levels\":{l},\"far_triangles\":{t},\"instance_triangles_if_all_far\":{score}}}", esc(g), esc(m)))
        .collect();
    j.push_str(&c.join(","));
    j.push_str("],\"notes\":\"Candidates need 2+ levels and static placements; single-level groups only add distance culling. STK 1.5 instances repeated SP mesh buffers automatically and computes LOD distances from the last level's bounding box; lod_distance is overwritten. Counts are static asset facts, not visible or rendered triangles.\"}");
    new_file(out, j.as_bytes())?;
    Ok(format!(
        "{} lod groups, {} placement keys, {} models parsed, {} skipped; top candidate: {}",
        groups.len(),
        placements.len(),
        models.values().filter(|m| m.is_some()).count(),
        parse_errors.len(),
        candidates.first().map_or("none".into(), |c| format!(
            "{} -> {} ({} instances, {} tris)",
            c.1, c.2, c.3, c.4
        ))
    ))
}

// --------------------------------------------- STK 1.5 LOD distance model

/// Mirrors LODNode::autoComputeLevel and getLevel at tag 1.5.
/// Returns (squared thresholds, squared min switch distance).
fn lod_thresholds(
    bbox: [[f32; 3]; 2],
    scale: [f32; 3],
    levels: usize,
    geometry_level: usize,
    multiplier: f32,
) -> (Vec<i32>, i32) {
    let e: [f32; 3] = std::array::from_fn(|k| bbox[1][k] - bbox[0][k]);
    let area = 2.0 * (e[0] * e[1] + e[0] * e[2] + e[1] * e[2]);
    let area = area * scale.iter().map(|s| s * s).sum::<f32>().sqrt();
    let p2 = 20.0 + 7.0 * (area + 10.0).sqrt();
    let p4 = 50.0 + 22.0 * (area + 2.0).sqrt().sqrt();
    let ratio = if p4 < 210.0 {
        p4 / 220.0
    } else if p4 < 230.0 {
        (105.0 + p4 * 0.5) / 220.0
    } else {
        1.0
    };
    let mut max_draw = ratio * p4 + (1.0 - ratio) * p2;
    max_draw *= [1.0, 1.42, 2.0, 2.84, 4.0, 5.7][geometry_level];
    let switch = max_draw * [0.75, 0.55, 0.4, 0.3, 0.23, 0.18][geometry_level];
    let min_switch = ((switch + 100.0) / 2.0) as i32;
    let step = (max_draw * max_draw) as i32 / levels as i32;
    let mut biais = levels as i32;
    let detail = (0..levels)
        .map(|i| {
            let d = (step / biais) * (i as i32 + 1);
            biais -= 1;
            (d as f32 * multiplier) as i32
        })
        .collect();
    (detail, min_switch * min_switch)
}

/// Visible level per distance band: which levels can ever be shown.
fn reachable_levels(detail: &[i32], min_switch_sq: i32) -> Vec<bool> {
    (0..detail.len())
        .map(|n| n + 1 >= detail.len() || min_switch_sq < detail[n])
        .collect()
}

fn lod_cmd(last: &Path, levels: usize, scale: [f32; 3], multiplier: f32) -> Result<String, String> {
    let spm = Spm::parse(&read_limited(last, MAX_SPM)?)?;
    let bb = spm.bbox();
    let mut o = format!("bbox {bb:?} scale {scale:?} levels {levels} multiplier {multiplier}\n");
    o.push_str("geometry_level  hide_beyond_m  level_upper_bounds_m  unreachable_levels\n");
    for g in 0..6 {
        let (d, ms) = lod_thresholds(bb, scale, levels, g, multiplier);
        let bounds: Vec<String> = d
            .iter()
            .map(|x| format!("{:.0}", (*x as f32).sqrt()))
            .collect();
        let skip: Vec<String> = (reachable_levels(&d, ms).iter().enumerate())
            .filter(|(_, r)| !**r)
            .map(|(i, _)| i.to_string())
            .collect();
        let _ = writeln!(
            o,
            "{g:>14}  {:>12.0}  {:<20}  {}",
            (*d.last().unwrap() as f32).sqrt(),
            bounds.join(","),
            if skip.is_empty() {
                "-".into()
            } else {
                skip.join(",")
            }
        );
    }
    o.push_str("Model of tag-1.5 source. The multiplier is 1.0 when scene complexity >= 1500. A level listed as unreachable is never drawn; level 0 unreachable means the near model would vanish.");
    Ok(o)
}

// ------------------------------------------------------------------ diff

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, (u64, String)>) -> Result<(), String> {
    check_path(dir)?;
    for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        let ty = e.file_type().map_err(|e| e.to_string())?;
        let p = e.path();
        if ty.is_symlink() {
            return Err(format!("{}: links are refused", p.display()));
        } else if ty.is_dir() {
            walk(root, &p, out)?;
        } else {
            let b = read_limited(&p, MAX_SPM)?;
            out.insert(
                p.strip_prefix(root).unwrap().to_path_buf(),
                (b.len() as u64, fnv(&b)),
            );
        }
    }
    Ok(())
}

#[test]
fn references_are_local_filenames() {
    assert!(local_name("house.spm"));
    for name in ["", "..", "../track", "C:track", r"..\track", "/track"] {
        assert!(!local_name(name));
    }
}

fn diff(a: &Path, b: &Path) -> Result<String, String> {
    let (mut x, mut y) = (BTreeMap::new(), BTreeMap::new());
    walk(a, a, &mut x)?;
    walk(b, b, &mut y)?;
    let mut lines = vec![];
    for (k, v) in &x {
        match y.get(k) {
            None => lines.push(format!("missing  {}", k.display())),
            Some(w) if w != v => lines.push(format!(
                "changed  {}  {} -> {} bytes",
                k.display(),
                v.0,
                w.0
            )),
            _ => {}
        }
    }
    for k in y.keys().filter(|k| !x.contains_key(*k)) {
        lines.push(format!("added    {}", k.display()));
    }
    lines.push(format!(
        "{} files compared, {} differences",
        x.len().max(y.len()),
        lines.len()
    ));
    Ok(lines.join("\n"))
}

// ----------------------------------------------------------------- tests

#[cfg(test)]
fn synthetic(grid: usize) -> Vec<u8> {
    // One textured material, normals + vertex colors, (grid+1)^2 planar vertices.
    let mut o = b"SP".to_vec();
    o.extend([0x0A, 0x03]);
    o.extend([0u8; 24]);
    o.extend(1u16.to_le_bytes());
    o.extend([5, b'a', b'.', b'p', b'n', b'g', 0]);
    o.extend(1u16.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    let n = grid + 1;
    o.extend(((n * n) as u32).to_le_bytes());
    o.extend(((grid * grid * 6) as u32).to_le_bytes());
    o.extend(0u16.to_le_bytes());
    for y in 0..n {
        for x in 0..n {
            for c in [x as f32, y as f32, 0.0] {
                o.extend(c.to_le_bytes());
            }
            o.extend([0, 0, 0, 0]);
            if x == 0 {
                o.extend([7, 8, 9, 10])
            } else {
                o.push(128)
            }
            o.extend([0, 0, 0, 0]); // uv 0,0 (half zero)
        }
    }
    for y in 0..grid {
        for x in 0..grid {
            let i = y * n + x;
            for t in [i, i + 1, i + n + 1, i, i + n + 1, i + n] {
                if n * n > 255 {
                    o.extend((t as u16).to_le_bytes())
                } else {
                    o.push(t as u8)
                }
            }
        }
    }
    o
}

#[test]
fn spm_round_trip_is_byte_exact() {
    for g in [4, 16] {
        let b = synthetic(g);
        let s = Spm::parse(&b).unwrap();
        assert_eq!(s.triangles(), g * g * 2);
        assert_eq!(s.write(), b);
    }
}

#[test]
fn rejects_truncation_skinned_writes_and_trailing_bytes() {
    let b = synthetic(4);
    assert!(Spm::parse(&b[..b.len() - 1]).is_err());
    let mut t = b.clone();
    t.push(0);
    assert!(Spm::parse(&t).is_err());
    let mut v = b.clone();
    v[2] = 0x10;
    assert!(Spm::parse(&v).is_err());
}

#[test]
fn clustering_reduces_and_preserves_box_material_and_records() {
    let s = Spm::parse(&synthetic(16)).unwrap();
    let r = simplify(&s, 4);
    let back = Spm::parse(&r.spm.write()).unwrap();
    assert!(back.triangles() < s.triangles() / 2, "{}", back.triangles());
    assert_eq!(back.bbox(), s.bbox());
    assert_eq!(back.materials, s.materials);
    let orig: HashSet<&Vec<u8>> = s.buffers().flat_map(|b| &b.vertices).collect();
    assert!(
        back.buffers()
            .flat_map(|b| &b.vertices)
            .all(|v| orig.contains(v))
    );
}

#[test]
fn thinning_drops_whole_cards_and_keeps_box() {
    // 16x16 grid where every cell is its own card (no shared vertices).
    let g = Spm::parse(&synthetic(4)).unwrap();
    let mut cards = g.clone();
    let b = &g.groups[0][0];
    let mut nb = Buffer {
        material: 0,
        vertices: vec![],
        indices: vec![],
    };
    for t in b.indices.chunks_exact(6) {
        for &i in t {
            nb.indices.push(nb.vertices.len() as u16);
            nb.vertices.push(b.vertices[i as usize].clone());
        }
    }
    cards.groups[0][0] = nb;
    // Separate cards: nudge each card so positions are not shared.
    for (c, chunk) in cards.groups[0][0].vertices.chunks_mut(6).enumerate() {
        for v in chunk {
            let z = c as f32 * 0.01;
            v[8..12].copy_from_slice(&z.to_le_bytes());
        }
    }
    let r = thin(&cards, 2);
    let back = Spm::parse(&r.spm.write()).unwrap();
    assert!(back.triangles() < cards.triangles());
    assert_eq!(back.triangles() % 2, 0, "cards stay whole");
    assert_eq!(back.bbox(), cards.bbox());
}

#[test]
fn scanner_separates_lod_definitions_from_placements() {
    let x = r#"<?xml version="1.0"?><scene><!-- <object model="no.spm"/> -->
<track model="t.spm"/><lod><group name="tree"><static-object lod_model="x" model="tree_a.spm" lod_group="tree" lod_distance="40"/></group></lod>
<object type="static" lod_instance="y" lod_group="tree" xyz="0 0 0"/><object type="static" model="rock.spm"/></scene>"#;
    let t = tags(x);
    let lod: Vec<_> = t
        .iter()
        .filter(|t| t.in_lod && t.attrs.contains_key("model"))
        .collect();
    assert_eq!(lod.len(), 1);
    assert_eq!(lod[0].attrs["model"], "tree_a.spm");
    let outside: Vec<_> = t
        .iter()
        .filter(|t| !t.in_lod && t.name == "object")
        .collect();
    assert_eq!(outside.len(), 2);
    assert!(
        !t.iter()
            .any(|t| t.attrs.get("model").is_some_and(|m| m == "no.spm"))
    );
}

#[test]
fn half_floats() {
    assert_eq!(half(15360), 1.0);
    assert_eq!(half(0x3800), 0.5);
    assert_eq!(half(0xC000), -2.0);
}

#[test]
fn lod_model_matches_source_arithmetic() {
    // 2x2x2 box: area 24, scale length sqrt(3).
    let bb = [[0.0; 3], [2.0; 3]];
    let (d, ms) = lod_thresholds(bb, [1.0; 3], 2, 0, 1.0);
    let area = 24.0 * 3f32.sqrt();
    let p2 = 20.0 + 7.0 * (area + 10.0).sqrt();
    let p4 = 50.0 + 22.0 * (area + 2.0).sqrt().sqrt();
    let r = p4 / 220.0;
    let max = r * p4 + (1.0 - r) * p2;
    let step = (max * max) as i32 / 2;
    assert_eq!(d, vec![step / 2, step * 2]);
    assert_eq!(ms, (((max * 0.75 + 100.0) / 2.0) as i32).pow(2));
    // A small prop: the min switch distance exceeds level 0, so it is skipped.
    assert_eq!(reachable_levels(&d, ms), vec![false, true]);
    assert_eq!(reachable_levels(&[400, 900], 100), vec![true, true]);
}
