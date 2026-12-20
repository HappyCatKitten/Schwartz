//! Schwartz is assembled with Cargo features. With default features off,
//! only the math helpers and deterministic noise generators are present.
#[cfg(feature = "animation")]
pub mod animation;
#[cfg(feature = "audio")]
pub mod audio;
#[cfg(all(feature = "renderer", target_arch = "wasm32"))]
mod bridge;
#[cfg(feature = "buoyancy")]
pub mod buoyancy;
#[cfg(feature = "physics")]
pub mod colliders;
#[cfg(feature = "constraints")]
pub mod constraints;
#[cfg(feature = "culling")]
pub mod culling;
#[cfg(feature = "renderer")]
pub mod engine;
#[cfg(any(feature = "gameplay", feature = "audio"))]
pub mod events;
#[cfg(feature = "flora")]
pub mod flora;
#[cfg(feature = "renderer")]
pub mod gpu;
#[cfg(all(feature = "renderer", feature = "terrain"))]
mod landmesh;
#[cfg(feature = "levels")]
pub mod level;
pub mod math;
#[cfg(feature = "geometry")]
pub mod mesh;
#[cfg(feature = "models")]
pub mod model;
pub mod noise;
#[cfg(feature = "physics")]
pub mod physics;
#[cfg(feature = "gameplay")]
pub mod player;
#[cfg(feature = "renderer")]
pub mod prefabs;
#[cfg(feature = "ray_mesh")]
pub mod ray_mesh;
#[cfg(feature = "renderer")]
pub mod render;
#[cfg(feature = "gameplay")]
pub mod runtime;
#[cfg(feature = "scene")]
pub mod scene;
#[cfg(all(feature = "physics_api", target_arch = "wasm32"))]
mod sim_bridge;
#[cfg(feature = "surfaces")]
pub mod surfaces;
#[cfg(feature = "swell")]
pub mod swell;
#[cfg(all(feature = "scene", not(feature = "terrain")))]
#[path = "flat.rs"]
pub mod terrain;
#[cfg(feature = "terrain")]
pub mod terrain;
#[cfg(feature = "renderer")]
pub mod visibility;

/// Sorted, comma-separated list of the modules linked by this configuration.
pub const MODULES: &str = env!("SCHWARTZ_MODULES");

#[cfg(all(feature = "desktop", feature = "levels"))]
include!(concat!(env!("OUT_DIR"), "/bundle.rs"));

#[cfg(feature = "lifecycle")]
pub mod lifecycle;

#[cfg(feature = "checkpoint")]
pub mod checkpoint;
#[cfg(feature = "clusters")]
pub mod cluster;
#[cfg(feature = "jobs")]
pub mod jobs;
#[cfg(all(feature = "audio", target_arch = "wasm32", not(feature = "renderer")))]
#[path = "audio/wasm.rs"]
mod mixer_bridge;
#[cfg(feature = "upscale")]
pub mod motion;
#[cfg(feature = "multiplayer")]
pub mod multiplayer;
#[cfg(feature = "navigation")]
pub mod navigation;
#[cfg(all(feature = "multiplayer", target_arch = "wasm32"))]
mod net_bridge;
#[cfg(feature = "occlusion")]
pub mod occlusion;
#[cfg(feature = "partition")]
pub mod partition;
#[cfg(feature = "radiance")]
pub mod radiance;
#[cfg(feature = "shadow_pages")]
pub mod shadow_pages;
#[cfg(feature = "stream_budget")]
pub mod stream_budget;
#[cfg(feature = "texture_stream")]
pub mod texture_stream;
#[cfg(feature = "virtual_geometry")]
pub mod virtual_geometry;
#[cfg(feature = "weather")]
pub mod weather;
