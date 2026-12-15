//! Paints selection capsules in their rail's coordinates.
use super::mirror::PlacedAt;
use argus_view_logic::motion::indicator::{Capsule, Motion, Rect, Selection};
use gpui_kit::gpui::{
    AnyElement, App, AppContext, Bounds, Context, Corners, Entity, Hsla, IntoElement,
    ParentElement, Pixels, Point, Render, RenderImage, Rgba, StyleRefinement, Styled, Window,
    canvas, div, fill, point, px, size,
};
use std::{cell::RefCell, collections::VecDeque, sync::Arc, time::Instant};

pub(super) use argus_view_logic::motion::indicator::Axis;

const RADIUS: f32 = 2.;
const CACHED_MASKS: usize = 16;

pub(super) struct SelectionIndicator<K> {
    view: Option<Entity<IndicatorView<K>>>,
    reset_pending: bool,
}

impl<K> Default for SelectionIndicator<K> {
    fn default() -> Self {
        Self {
            view: None,
            reset_pending: false,
        }
    }
}

struct Target<K> {
    key: K,
    rect: Rect,
    axis: Axis,
    accent: Hsla,
}

struct IndicatorView<K> {
    selection: Selection<K>,
    target: Target<K>,
}

impl<K: Copy + Eq + 'static> SelectionIndicator<K> {
    pub(super) fn reset(&mut self) {
        // The top tabs can change width every frame. Keep the view across reflows.
        self.reset_pending = true;
    }

    /// Draws capsules relative to an absolute child at the origin of the rail.
    /// The caller supplies their rest bounds in unscrolled rail coordinates.
    pub(super) fn draw(
        &mut self,
        selection: Option<(K, Bounds<Pixels>)>,
        axis: Axis,
        accent: Hsla,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let Some((key, bounds)) = selection
            .filter(|(_, bounds)| bounds.size.width > px(0.) && bounds.size.height > px(0.))
        else {
            self.reset();
            return None;
        };
        let target = Target {
            key,
            rect: Rect {
                x: bounds.origin.x.into(),
                y: bounds.origin.y.into(),
                width: bounds.size.width.into(),
                height: bounds.size.height.into(),
            },
            axis,
            accent,
        };
        let reset = std::mem::take(&mut self.reset_pending);
        let view = if let Some(view) = &self.view {
            view.update(cx, |view, _| {
                if reset {
                    view.selection.reset();
                }
                view.target = target;
            });
            view
        } else {
            self.view.insert(cx.new(|_| IndicatorView {
                selection: Selection::default(),
                target,
            }))
        };
        // The stretch must never change the scroll extent or intercept input.
        // Horizontal positions are measured, vertical ones follow the leading edge.
        let layer = div().absolute().top_0().size(px(0.));
        let layer = match axis {
            Axis::Horizontal => layer.left_at(px(0.)),
            Axis::Vertical => layer.left_0(),
        };
        let indicator = view
            .clone()
            .cached(StyleRefinement::default().size(px(0.)))
            .following();
        Some(layer.child(indicator).into_any_element())
    }
}

impl<K: Copy + Eq + 'static> Render for IndicatorView<K> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Target {
            key,
            rect,
            axis,
            accent,
        } = self.target;
        let motion = if cx.reduce_motion() {
            Motion::Snap
        } else {
            Motion::Animate
        };
        let frame = self
            .selection
            .sample(Some((key, rect)), axis, Instant::now(), motion)
            .expect("a visible indicator has a target");
        if frame.outgoing.is_some() {
            window.request_isolated_animation_frame();
        }
        let mirrored_vertical =
            axis == Axis::Vertical && gpui_kit::gpui::is_right_to_left_interface();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                for mut capsule in frame.outgoing.into_iter().chain([frame.incoming]) {
                    if mirrored_vertical {
                        capsule.bounds.x = -capsule.bounds.x - capsule.bounds.width;
                    }
                    paint_capsule(capsule, bounds.origin, accent, window);
                }
            },
        )
        .size(px(0.))
    }
}

fn paint_capsule(capsule: Capsule, origin: Point<Pixels>, accent: Hsla, window: &mut Window) {
    let Rect {
        x,
        y,
        width,
        height,
    } = capsule.bounds;
    if capsule.opacity <= 0. || width <= 0. || height <= 0. {
        return;
    }
    let bounds = Bounds {
        origin: origin + point(px(x), px(y)),
        size: size(px(width), px(height)),
    };
    if capsule.rest.width != width || capsule.rest.height != height {
        let rgba = Rgba::from(accent);
        let bgra = [rgba.b, rgba.g, rgba.r, rgba.a].map(|channel| (channel * 255.).round() as u8);
        let texture = capsule_mask(
            MaskKey {
                width: capsule.rest.width,
                height: capsule.rest.height,
                scale: window.scale_factor(),
                bgra,
            },
            window,
        );
        let painted = window.with_visual_transform(Point::default(), capsule.opacity, |window| {
            window.paint_image_subpixel_static(bounds, texture, 0)
        });
        if painted.is_ok() {
            return;
        }
    }
    let corners = Corners::from(px(RADIUS)).clamp_radii_for_quad_size(bounds.size);
    window.paint_quad(fill(bounds, accent.opacity(capsule.opacity)).corner_radii(corners));
}

#[derive(Clone, Copy, PartialEq)]
struct MaskKey {
    width: f32,
    height: f32,
    scale: f32,
    bgra: [u8; 4],
}

thread_local! {
    static CAPSULE_MASKS: RefCell<VecDeque<(MaskKey, Arc<RenderImage>)>> = const {
        RefCell::new(VecDeque::new())
    };
}

fn capsule_mask(key: MaskKey, window: &mut Window) -> Arc<RenderImage> {
    CAPSULE_MASKS.with_borrow_mut(|masks| {
        if let Some(index) = masks.iter().position(|(cached, _)| *cached == key)
            && let Some(entry) = masks.remove(index)
        {
            let image = entry.1.clone();
            masks.push_back(entry);
            return image;
        }

        // Rasterize only the rest shape. Scaling the image in the compositor
        // stretches the corner arcs along with the capsule, as in WinUI.
        let raster_width = (2. * key.scale * key.width).ceil() as u32;
        let raster_height = (2. * key.scale * key.height).ceil() as u32;
        let radius = RADIUS.min(key.width / 2.).min(key.height / 2.);
        let half_width = key.width / 2.;
        let half_height = key.height / 2.;
        let [b, g, r, a] = key.bgra;
        let mask = image::RgbaImage::from_fn(raster_width, raster_height, |x, y| {
            let inside = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                .into_iter()
                .filter(|&(sx, sy)| {
                    let x = (x as f32 + sx) / raster_width as f32 * key.width - half_width;
                    let y = (y as f32 + sy) / raster_height as f32 * key.height - half_height;
                    let dx = (x.abs() - (half_width - radius)).max(0.);
                    let dy = (y.abs() - (half_height - radius)).max(0.);
                    dx * dx + dy * dy <= radius * radius
                })
                .count();
            let coverage = (usize::from(a) * inside + 2) / 4;
            image::Rgba([b, g, r, coverage as u8])
        });
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(mask)]));
        if masks.len() == CACHED_MASKS
            && let Some((_, evicted)) = masks.pop_front()
        {
            // An evicted image may have no atlas entry in the current window.
            let _ = window.drop_image(evicted);
        }
        masks.push_back((key, image.clone()));
        image
    })
}
