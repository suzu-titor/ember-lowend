use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub source: String,
    pub version: String,
    pub metric: String,
    pub pid: u32,
    pub swap_chain: String,
    pub window: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub run_id: String,
    pub evidence: String,
    pub game: String,
    pub game_build: String,
    pub adapter_version: String,
    pub machine_class: String,
    pub machine_id: Option<String>,
    pub driver: String,
    pub backend: String,
    pub scene: String,
    pub camera: String,
    pub power: String,
    pub output_px: [u32; 2],
    pub internal_px: [u32; 2],
    pub cap_fps: Option<u32>,
    pub vsync: bool,
    pub profile: String,
    pub effective_settings: BTreeMap<String, serde_json::Value>,
    pub treatment_keys: Vec<String>,
    pub capture: Capture,
    pub target_fps: u32,
}
pub mod adapters;
pub mod doctor;
pub mod geometry;
pub mod images;
pub mod metrics;
pub mod native;
pub mod repeatability;
pub mod report;
pub mod series;
pub mod trace;
