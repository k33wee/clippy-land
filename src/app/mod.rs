mod handlers;
mod history_store;
mod icons;
mod messages;
mod model;
mod surfaces;
mod view;

pub use messages::Message;
pub use model::AppModel;
/// Startup options chosen from the command line.
#[derive(Debug, Clone, Copy, Default)]
pub struct AppFlags {
    /// Whether the popup should open as soon as the applet starts.
    pub open_popup_on_start: bool,
}

use crate::app::model::SettingsDraft;
use crate::services::clipboard;
use crate::settings::AppSettings;
use cosmic::iced::platform_specific::shell::wayland::commands::layer_surface::{
    self, KeyboardInteractivity,
};
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::{
    IcedMargin, SctkLayerSurfaceSettings,
};
use cosmic::iced::{Limits, Subscription, window::Id};
use cosmic::prelude::*;
use std::time::{Duration, Instant};

/// Stable id of the history scrollable, used by scroll commands.
#[must_use]
pub(super) fn history_scroll_id() -> cosmic::iced::core::widget::Id {
    cosmic::iced::core::widget::Id::new("history-scroll")
}

/// Stable id of the text preview scrollable.
#[must_use]
pub(super) fn text_overlay_scroll_id() -> cosmic::iced::core::widget::Id {
    cosmic::iced::core::widget::Id::new("text-overlay-scroll")
}

/// Describes the layer surface used by the keyboard-shortcut popup for the
/// given placement.
#[must_use]
pub(in crate::app) fn history_layer_surface_settings(
    id: Id,
    placement: surfaces::TogglePopupPlacement,
) -> SctkLayerSurfaceSettings {
    let (margin, height, exclusive_zone) = match placement {
        // Opposing horizontal anchors plus margins produce the desired small
        // surface while still letting the compositor choose its width.
        surfaces::TogglePopupPlacement::NearFocusedWindow { rect, right_margin } => (
            IcedMargin {
                top: rect.y,
                left: rect.x,
                right: right_margin,
                bottom: 0,
            },
            rect.height as u32,
            // Geometry is relative to the output, not the reserved work area.
            -1,
        ),
        surfaces::TogglePopupPlacement::ActiveMonitorStrip => {
            (IcedMargin::default(), surfaces::TOGGLE_POPUP_HEIGHT, 0)
        }
    };
    SctkLayerSurfaceSettings {
        id,
        keyboard_interactivity: KeyboardInteractivity::OnDemand,
        // COSMIC Panel's layer proxy omits the initial configure when an
        // exact fixed size is requested. An unspecified width ensures the
        // compositor chooses a size and the proxy forwards that configure.
        anchor: layer_surface::Anchor::TOP
            | layer_surface::Anchor::LEFT
            | layer_surface::Anchor::RIGHT,
        namespace: "clippy-land".into(),
        margin,
        exclusive_zone,
        size: Some((None, Some(height))),
        size_limits: Limits::NONE.min_width(1.0).min_height(1.0),
        ..Default::default()
    }
}

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;

    type Flags = AppFlags;

    type Message = Message;

    /// Unique identifier in RDNN (reverse domain name notation) format
    const APP_ID: &'static str = "io.github.k33wee.clippy-land";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, flags: Self::Flags) -> (Self, Task<cosmic::Action<Self::Message>>) {
        let init_started = Instant::now();

        let stage_started = Instant::now();
        let settings = AppSettings::load().normalized();
        init_timing_log(
            "settings loaded and normalized",
            init_started,
            stage_started.elapsed(),
        );

        let stage_started = Instant::now();
        clipboard::configure_image_capture(settings.capture_images);
        clipboard::configure_limits(settings.max_image_bytes, settings.max_image_dimension_px);
        init_timing_log(
            "runtime image limits configured",
            init_started,
            stage_started.elapsed(),
        );

        let mut core = core;
        // Disable automatic theme radii for layer surfaces: COSMIC Panel can
        // reject the radius before a newly opened layer surface is fully
        // configured, disconnecting the applet before it can show the popup.
        core.set_auto_corner_radius(cosmic::core::Auto::Window | cosmic::core::Auto::Popup);

        let mut app = AppModel {
            core,
            settings_draft: SettingsDraft::from_settings(&settings),
            settings,
            toplevel_tracker: crate::services::toplevel::Tracker::started(),
            ..Default::default()
        };

        let stage_started = Instant::now();
        let loaded = history_store::load(&app.settings);
        app.history = loaded.history;
        app.legacy_history = loaded.pinned_only_manifest;
        // The pins of the manifest come back within the limits, but the
        // settings may have changed since it was saved.
        let before = history_fingerprint(&app.history);
        handlers::reconcile_history(&mut app);
        if loaded.unsaved || history_fingerprint(&app.history) != before {
            app.history_revision = 1;
        }
        init_timing_log("history loaded", init_started, stage_started.elapsed());

        let stage_started = Instant::now();
        icons::prewarm_popup_icons();
        init_timing_log(
            "popup icons prewarmed",
            init_started,
            stage_started.elapsed(),
        );

        let stage_started = Instant::now();
        handlers::prewarm_for_first_popup(&mut app);
        init_timing_log(
            "popup thumbnail handles prewarmed",
            init_started,
            stage_started.elapsed(),
        );

        let stage_started = Instant::now();
        app.recompute_filtered_indices();
        init_timing_log(
            "filtered indices recomputed",
            init_started,
            stage_started.elapsed(),
        );

        let save = handlers::save_history_if_due(&mut app);
        if flags.open_popup_on_start {
            app.begin_popup_open_trace("startup");
            let task = surfaces::open_layer_surface_popup(&mut app);

            (app, task.chain(save))
        } else {
            (app, save)
        }
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    /// Describes the interface based on the current state of the application model
    fn view(&self) -> Element<'_, Self::Message> {
        view::view(self)
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        view::view_window(self, _id)
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        handlers::subscription(self)
    }

    /// Handles messages emitted by the application and its widgets
    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        handlers::update(self, message)
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

/// Cheap summary of what the history holds, to tell whether reconciling the
/// limits changed anything.
fn history_fingerprint(history: &std::collections::VecDeque<model::HistoryItem>) -> (usize, usize) {
    (
        history.len(),
        history.iter().filter(|item| item.pinned).count(),
    )
}

fn init_timing_log(label: &'static str, init_started: Instant, stage_elapsed: Duration) {
    if std::env::var_os("CLIPPY_LAND_DEBUG_TIMING").is_some() {
        crate::log_line!(
            "[clippy-land timing] init stage: {label} at {:.2}ms (stage={:.2}ms)",
            duration_ms(init_started.elapsed()),
            duration_ms(stage_elapsed)
        );
    }
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::toplevel::WindowRect;

    fn near_window(rect: WindowRect) -> surfaces::TogglePopupPlacement {
        surfaces::TogglePopupPlacement::NearFocusedWindow {
            rect,
            right_margin: 12,
        }
    }

    #[test]
    fn near_window_placement_anchors_to_the_focused_window_and_keeps_its_height() {
        let rect = WindowRect {
            x: 10,
            y: 30,
            width: 800,
            height: 600,
        };
        let settings = history_layer_surface_settings(Id::unique(), near_window(rect));

        assert_eq!(
            (
                settings.margin.top,
                settings.margin.left,
                settings.margin.right,
                settings.margin.bottom
            ),
            (30, 10, 12, 0)
        );
        assert_eq!(settings.exclusive_zone, -1);
        assert_eq!(settings.size, Some((None, Some(600))));
        assert_eq!(settings.namespace, "clippy-land");
        assert_eq!(
            settings.keyboard_interactivity,
            KeyboardInteractivity::OnDemand
        );
        assert!(settings.anchor.contains(
            layer_surface::Anchor::TOP | layer_surface::Anchor::LEFT | layer_surface::Anchor::RIGHT
        ));
        assert!(!settings.anchor.contains(layer_surface::Anchor::BOTTOM));
        let minimum = settings.size_limits.min();
        assert_eq!((minimum.width, minimum.height), (1.0, 1.0));
    }

    #[test]
    fn fallback_placement_uses_the_top_strip_with_no_margins() {
        let settings = history_layer_surface_settings(
            Id::unique(),
            surfaces::TogglePopupPlacement::ActiveMonitorStrip,
        );

        assert_eq!(
            (
                settings.margin.top,
                settings.margin.left,
                settings.margin.right,
                settings.margin.bottom
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(settings.exclusive_zone, 0);
        assert_eq!(
            settings.size,
            Some((None, Some(surfaces::TOGGLE_POPUP_HEIGHT)))
        );
    }

    #[test]
    fn duration_ms_converts_without_precision_loss_for_typical_values() {
        assert_eq!(duration_ms(Duration::from_millis(1250)), 1250.0);
        assert_eq!(duration_ms(Duration::from_micros(1500)), 1.5);
        assert_eq!(duration_ms(Duration::ZERO), 0.0);
    }
}
