//! Line-free appearance for the kit's built-in split resize handles.
//! Hit testing, cursor, drag and panel sizing remain owned by gpui-kit.
use std::rc::Rc;

use gpui::{prelude::*, *};
use gpui_kit::{
    base::{ResizeHandleContext, ResizeHandleRenderer, ResizeHandleState, Transition, transition},
    component::ActiveTheme,
};

pub fn appearance() -> ResizeHandleRenderer {
    Rc::new(|handle, window, cx| Some(render(handle, window, cx)))
}

// Match the kit's engagement stages without its always-visible hairline.
fn indicator(state: ResizeHandleState) -> (Pixels, f32) {
    match state {
        ResizeHandleState::Idle => (px(0.), 0.),
        ResizeHandleState::Hovered => (px(20.), 0.35),
        ResizeHandleState::Pressed => (px(28.), 0.6),
        ResizeHandleState::Dragging => (px(44.), 0.9),
    }
}

fn render(handle: &ResizeHandleContext, window: &mut Window, cx: &mut App) -> AnyElement {
    let (target_length, target_opacity) = indicator(handle.state());
    let motion = cx.theme().motion_tokens();
    let policy = Transition::new(motion.duration_fast).easing(motion.easing_move.clone());
    // Sample even while idle so fade-out completes and the next hover starts
    // from the retained value. Kit motion also respects reduced-motion policy.
    let length = transition(
        "split-handle-length",
        target_length,
        policy.clone(),
        window,
        cx,
    );
    let opacity =
        transition("split-handle-opacity", target_opacity, policy, window, cx).clamp(0., 1.);
    let axis = handle.axis();

    div()
        .flex_none()
        .flex()
        // Keep the same transparent 1px carrier as the kit, but paint no line.
        .map(|carrier| match axis {
            Axis::Horizontal => carrier.w(px(1.)).h_full().items_center(),
            _ => carrier.h(px(1.)).w_full().items_start().justify_center(),
        })
        .when(length > px(0.5), |carrier| {
            carrier.child(
                div()
                    .flex_none()
                    .rounded(cx.theme().radius_full())
                    .bg(cx.theme().muted_foreground)
                    .opacity(opacity)
                    .map(|pill| match axis {
                        Axis::Horizontal => pill.w(px(3.)).h(length).ml(px(-1.)),
                        _ => pill.h(px(3.)).w(length).mt(px(-1.)),
                    }),
            )
        })
        .into_any_element()
}
