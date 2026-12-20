//! The shared scene block must fit the 16 KiB WebGL 2 floor even when
//! every optional field is enabled. Both current shader layouts consist of
//! whole 16-byte slots. Reject any unfamiliar type rather than guessing.
#![cfg(feature = "renderer")]

use schwartz::gpu::{Frame, Light};
use std::mem::size_of;

fn block<'a>(src: &'a str, label: &str) -> &'a str {
    src.split_once(label).unwrap().1.split_once('}').unwrap().0
}

fn bytes(ty: &str) -> usize {
    match ty {
        "vec4" | "uvec4" | "vec4u" | "vec4f" => 16,
        "mat4" | "mat4x4f" => 64,
        "Light" | "PointLight" => size_of::<Light>(),
        _ => panic!("Unknown frame type {ty}"),
    }
}

fn glsl_size(src: &str) -> usize {
    src.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|decl| {
            let (ty, names) = decl.split_once(char::is_whitespace).unwrap();
            let count: usize = names
                .split(',')
                .map(|name| {
                    name.split_once('[').map_or(1, |(_, n)| {
                        n.trim_end_matches(']').parse::<usize>().unwrap()
                    })
                })
                .sum();
            count * bytes(ty)
        })
        .sum()
}

fn wgsl_size(src: &str) -> usize {
    let mut enabled = vec![true];
    let mut size = 0;
    for line in src.lines().map(str::trim) {
        if let Some(flag) = line.strip_prefix("// @if ") {
            enabled
                .push(*enabled.last().unwrap() && schwartz::MODULES.split(',').any(|m| m == flag));
        } else if line == "// @end" {
            enabled.pop().unwrap();
        } else if *enabled.last().unwrap() && !line.is_empty() {
            let (_, decl) = line.split_once(':').unwrap();
            let ty = decl
                .split("//")
                .next()
                .unwrap()
                .trim()
                .trim_end_matches(',');
            if let Some(body) = ty.strip_prefix("array<") {
                let (element, count) = body.trim_end_matches('>').split_once(',').unwrap();
                size += bytes(element) * count.trim().parse::<usize>().unwrap();
            } else {
                size += bytes(ty);
            }
        }
    }
    assert_eq!(enabled, vec![true]);
    size
}

#[test]
fn rust_and_both_browser_uniform_sizes_agree() {
    let gl = include_str!(concat!(env!("OUT_DIR"), "/frame.glsl"));
    let wg = include_str!("../web/gpu/frame.wgsl");
    assert_eq!(
        glsl_size(block(gl, "struct PointLight {")),
        size_of::<Light>()
    );
    assert_eq!(wgsl_size(block(wg, "struct Light {")), size_of::<Light>());
    assert_eq!(
        glsl_size(block(gl, "uniform Globals {")),
        size_of::<Frame>()
    );
    assert_eq!(wgsl_size(block(wg, "struct Frame {")), size_of::<Frame>());
    assert!(size_of::<Frame>() <= 16 * 1024);
    eprintln!(
        "Verified {} frame bytes on all three layouts",
        size_of::<Frame>()
    );
}
