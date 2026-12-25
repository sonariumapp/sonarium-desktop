
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, prelude::*, px, relative, rgba, Bounds, Context, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, SharedString,
};
use sonarium_themes::Color;

pub type SliderBounds = Rc<Cell<Bounds<Pixels>>>;

pub fn new_slider_bounds() -> SliderBounds {
    Rc::new(Cell::new(Bounds::default()))
}

fn ratio_from_x(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width);
    if width <= 1.0 {
        return 0.0;
    }
    let origin = f32::from(bounds.origin.x);
    ((f32::from(x) - origin) / width).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
pub fn continuous_slider<V: 'static>(
    id: impl Into<SharedString>,
    ratio: f32,
    track_color: Color,
    fill_color: Color,
    thumb_color: Color,
    enabled: bool,
    bounds: SliderBounds,
    cx: &mut Context<V>,
    on_change: impl Fn(&mut V, f32, &mut Context<V>) + 'static,
) -> gpui::AnyElement {
    let ratio = ratio.clamp(0.0, 1.0);
    let bounds_paint = bounds.clone();
    let bounds_down = bounds.clone();
    let bounds_move = bounds;
    let on_change = Rc::new(on_change);
    let on_down = on_change.clone();
    let on_move = on_change;

    let mut el = div()
        .id(id.into())
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(px(18.0))
        .when(enabled, |d| d.cursor_pointer())
        // grab bounds on paint so mouse pos maps to 0..1
        .child(
            canvas(
                move |b, _, _| {
                    bounds_paint.set(b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(rgba(track_color.to_rgba_u32()))
                .child(
                    div()
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .w(relative(ratio))
                        .bg(rgba(fill_color.to_rgba_u32())),
                ),
        );

    if enabled {
        // thumb knob
        el = el
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(relative(ratio))
                    .ml(px(-6.0))
                    .size(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgba(thumb_color.to_rgba_u32()))
                    .border(px(2.0))
                    .border_color(rgba(fill_color.to_rgba_u32())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let b = bounds_down.get();
                    let next = ratio_from_x(b, event.position.x);
                    on_down(this, next, cx);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    let b = bounds_move.get();
                    let next = ratio_from_x(b, event.position.x);
                    on_move(this, next, cx);
                    cx.notify();
                }
            }));
    }

    el.into_any_element()
}

/// Like `continuous_slider`, but previews while dragging (`on_preview`) and
/// only commits once on mouse release (`on_commit`), preventing audio seek
/// stutter/fast-forward bursts during mouse drags.
#[allow(clippy::too_many_arguments)]
pub fn scrub_slider<V: 'static>(
    id: impl Into<SharedString>,
    ratio: f32,
    track_color: Color,
    fill_color: Color,
    thumb_color: Color,
    enabled: bool,
    bounds: SliderBounds,
    cx: &mut Context<V>,
    on_preview: impl Fn(&mut V, f32, &mut Context<V>) + 'static,
    on_commit: impl Fn(&mut V, f32, &mut Context<V>) + 'static,
) -> gpui::AnyElement {
    let ratio = ratio.clamp(0.0, 1.0);
    let bounds_paint = bounds.clone();
    let bounds_down = bounds.clone();
    let bounds_move = bounds.clone();
    let bounds_up = bounds;
    let on_preview = Rc::new(on_preview);
    let on_down = on_preview.clone();
    let on_move = on_preview;

    let mut el = div()
        .id(id.into())
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(px(18.0))
        .when(enabled, |d| d.cursor_pointer())
        .child(
            canvas(
                move |b, _, _| {
                    bounds_paint.set(b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(rgba(track_color.to_rgba_u32()))
                .child(
                    div()
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .w(relative(ratio))
                        .bg(rgba(fill_color.to_rgba_u32())),
                ),
        );

    if enabled {
        el = el
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(relative(ratio))
                    .ml(px(-6.0))
                    .size(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgba(thumb_color.to_rgba_u32()))
                    .border(px(2.0))
                    .border_color(rgba(fill_color.to_rgba_u32())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let b = bounds_down.get();
                    let next = ratio_from_x(b, event.position.x);
                    on_down(this, next, cx);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    let b = bounds_move.get();
                    let next = ratio_from_x(b, event.position.x);
                    on_move(this, next, cx);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseUpEvent, _, cx| {
                    let b = bounds_up.get();
                    let next = ratio_from_x(b, event.position.x);
                    on_commit(this, next, cx);
                    cx.notify();
                }),
            );
    }

    el.into_any_element()
}
