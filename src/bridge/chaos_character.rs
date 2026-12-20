//! Apply imported CharacterMovement parameters to the active walking session.
#[no_mangle]
pub extern "C" fn chaos_character(
    radius: f32,
    half_height: f32,
    eye: f32,
    step: f32,
    slope: f32,
    gravity: f32,
) -> bool {
    super::with(|ctx| {
        let activated = ctx.game.as_mut().is_some_and(|game| {
            game.chaos_character([radius, half_height, eye, step, slope, gravity])
                .is_ok()
        });
        if activated {
            // play(1) populated telemetry before the profile replaced flight.
            super::buffer(|data| ctx.telemetry(data));
        }
        activated
    })
}
