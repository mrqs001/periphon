//! A transparent layer receives the outside press even before a compositor grants
//! keyboard focus. Only a visible popup owns this layer.
use rune::{El, col};
pub fn viewport<S: 'static>(
    content: El,
    locate: impl Fn(&mut S, rune::PointerEvent) + 'static,
    contains: impl Fn(&S, rune::PointerEvent) -> bool + 'static,
    dismiss: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    col()
        .w_full()
        .h_full()
        .center()
        .on_pointer_move_local(move |s: &mut S, e, _| locate(s, e))
        .child(content.on_any_press(move |s: &mut S, _, p, tx| {
            if !inside_panel(p) || !contains(s, p) {
                dismiss(s, tx);
            }
        }))
}
fn inside_panel(p: rune::PointerEvent) -> bool {
    (0.0..p.w).contains(&p.x) && (0.0..p.h).contains(&p.y)
}
pub fn clamp_origin(pointer: f32, offset: f32, size: f32, extent: f32) -> f32 {
    (pointer - offset).clamp(0., (extent - size).max(0.))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pressing_outside_an_anchored_popup_dismisses_on_button_down() {
        let mut rt = rune::Runtime::new(
            0u32,
            |_, _| {
                viewport(
                    rune::el().absolute(100., 80.).size(200., 150.),
                    |_, _| {},
                    |_, _| true,
                    |s: &mut u32, _| *s += 1,
                )
            },
            (800., 600.),
            rune::Env::new(true, 1.),
        );
        rt.frame(0.);
        for (x, y, expected) in [
            (150., 95., 0),
            (99., 100., 1),
            (300., 200., 2),
            (760., 510., 3),
        ] {
            rt.pointer_down(x, y);
            rt.frame(0.);
            assert_eq!(rt.state, expected);
            rt.pointer_up(x, y);
            rt.frame(0.);
        }
    }
    #[test]
    fn placement_stays_on_screen() {
        assert_eq!(clamp_origin(5., 160., 320., 1280.), 0.);
        assert_eq!(clamp_origin(1270., 160., 320., 1280.), 960.);
        assert_eq!(clamp_origin(80., 160., 320., 240.), 0.);
    }
}
