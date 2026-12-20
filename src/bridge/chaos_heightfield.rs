//! An imported Landscape belongs to the loaded scene and survives play restarts.
use super::{buffer, with};

#[no_mangle]
pub extern "C" fn chaos_heightfield() -> bool {
    with(|ctx| buffer(|data| ctx.scene.ground.install_heightfield(data).is_ok()))
}
