// SPDX-License-Identifier: MIT OR Apache-2.0
//! App windows in the space, which can be drawn larger or smaller than everything else (D102).
//!
//! An app's own size is Smithay's client scale: the app sees a smaller or larger output, so it
//! lays itself out in fewer or more of its own units, and the compositor shows each of its units
//! as `factor` logical units. Smithay converts surface sizes, input and output sizes, but leaves
//! xdg window geometry and popup positions in the app's units, so this wrapper places popups and
//! reports the window's geometry in logical units. With a factor of 1 it is plain Smithay.

use std::ops::Deref;

use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::{AsRenderElements, Kind};
use smithay::backend::renderer::{ImportAll, Renderer};
use smithay::desktop::space::SpaceElement;
use smithay::desktop::utils::{bbox_from_surface_tree, under_from_surface_tree};
use smithay::desktop::{PopupManager, Window, WindowSurfaceType};
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Physical, Point, Rectangle, Scale};
use smithay::wayland::seat::WaylandFocus;

/// A window of an app, mapped in the space.
#[derive(Debug, Clone, PartialEq)]
pub struct AppWindow(Window);

impl AppWindow {
    /// Wrap a window.
    pub fn new(window: Window) -> AppWindow {
        AppWindow(window)
    }

    /// The window inside.
    pub fn window(&self) -> &Window {
        &self.0
    }

    /// How many logical units one of the app's own units takes: its size (D102), 1 when it has
    /// none.
    pub fn factor(&self) -> f64 {
        self.0.wl_surface().map_or(1.0, |s| factor_of(&s))
    }

    /// Where the popups go, in logical units from the window's surface origin.
    fn popups(&self) -> Vec<(smithay::desktop::PopupKind, Point<i32, Logical>)> {
        let Some(surface) = self.0.wl_surface() else {
            return Vec::new();
        };
        let k = self.factor();
        let geometry = self.0.geometry().loc;
        PopupManager::popups_for_surface(&surface)
            .map(|(popup, at)| {
                let offset = scale_point(geometry + at - popup.geometry().loc, k);
                (popup, offset)
            })
            .collect()
    }

    /// The surface under `point`, given from the window's surface origin, as
    /// [`Window::surface_under`] with popups placed in logical units.
    pub fn surface_under(
        &self,
        point: Point<f64, Logical>,
        surface_type: WindowSurfaceType,
    ) -> Option<(WlSurface, Point<i32, Logical>)> {
        let surface = self.0.wl_surface()?;
        if surface_type.contains(WindowSurfaceType::POPUP) {
            for (popup, offset) in self.popups() {
                if let Some(hit) =
                    under_from_surface_tree(popup.wl_surface(), point, offset, surface_type)
                {
                    return Some(hit);
                }
            }
        }
        if surface_type.contains(WindowSurfaceType::TOPLEVEL) {
            return under_from_surface_tree(&surface, point, (0, 0), surface_type);
        }
        None
    }
}

impl Deref for AppWindow {
    type Target = Window;
    fn deref(&self) -> &Window {
        &self.0
    }
}

/// The size of the app that owns `surface` (D102): 1 over its client scale.
pub fn factor_of(surface: &WlSurface) -> f64 {
    factor(surface, crate::state::ClientState::client_scale)
}

/// The size the app that owns `surface` is moving to, which it may not have taken yet (D104).
/// Configures and the scale it is told use this; its picture and input use [`factor_of`].
pub fn target_factor_of(surface: &WlSurface) -> f64 {
    factor(surface, crate::state::ClientState::target_scale)
}

fn factor(surface: &WlSurface, scale: fn(&crate::state::ClientState) -> f64) -> f64 {
    let c = surface
        .client()
        .and_then(|c| c.get_data::<crate::state::ClientState>().map(scale))
        .unwrap_or(1.0);
    if c.is_finite() && c > 0.0 {
        1.0 / c
    } else {
        1.0
    }
}

/// `p`, in the app's units, in logical units.
fn scale_point(p: Point<i32, Logical>, k: f64) -> Point<i32, Logical> {
    if (k - 1.0).abs() < 1e-9 {
        return p;
    }
    p.to_f64().upscale(k).to_i32_round()
}

impl IsAlive for AppWindow {
    fn alive(&self) -> bool {
        self.0.alive()
    }
}

impl SpaceElement for AppWindow {
    fn geometry(&self) -> Rectangle<i32, Logical> {
        let g = SpaceElement::geometry(&self.0);
        let k = self.factor();
        if (k - 1.0).abs() < 1e-9 {
            return g;
        }
        Rectangle::new(
            scale_point(g.loc, k),
            g.size.to_f64().upscale(k).to_i32_round(),
        )
    }

    fn bbox(&self) -> Rectangle<i32, Logical> {
        let mut bbox = self.0.bbox();
        for (popup, offset) in self.popups() {
            bbox = bbox.merge(bbox_from_surface_tree(popup.wl_surface(), offset));
        }
        bbox
    }

    fn is_in_input_region(&self, point: &Point<f64, Logical>) -> bool {
        self.surface_under(*point, WindowSurfaceType::ALL).is_some()
    }

    fn z_index(&self) -> u8 {
        SpaceElement::z_index(&self.0)
    }

    fn set_activate(&self, activated: bool) {
        SpaceElement::set_activate(&self.0, activated);
    }

    fn output_enter(&self, output: &Output, overlap: Rectangle<i32, Logical>) {
        SpaceElement::output_enter(&self.0, output, overlap);
    }

    fn output_leave(&self, output: &Output) {
        SpaceElement::output_leave(&self.0, output);
    }

    fn refresh(&self) {
        SpaceElement::refresh(&self.0);
    }
}

impl<R> AsRenderElements<R> for AppWindow
where
    R: Renderer + ImportAll,
    R::TextureId: Clone + 'static,
{
    type RenderElement = WaylandSurfaceRenderElement<R>;

    fn render_elements<C: From<WaylandSurfaceRenderElement<R>>>(
        &self,
        renderer: &mut R,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        let Some(surface) = self.0.wl_surface() else {
            return Vec::new();
        };
        // Popups first, so they are drawn above the window.
        let mut elements: Vec<C> = Vec::new();
        for (popup, offset) in self.popups() {
            elements.extend(render_elements_from_surface_tree(
                renderer,
                popup.wl_surface(),
                location + offset.to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            ));
        }
        elements.extend(render_elements_from_surface_tree(
            renderer,
            &surface,
            location,
            scale,
            alpha,
            Kind::Unspecified,
        ));
        elements
    }
}
