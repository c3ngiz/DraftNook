use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use draftnook_ui::{Theme, fonts};
use eframe::egui::{self, Align2, Rect, ViewportCommand, vec2};

use super::{Progress, Result, VERSION, animation};
use crate::settings::Settings;

const CORNER_RADIUS: f32 = 20.;

struct Splash {
    start: Instant,
    progress: Progress,
    target: Option<String>,
    mark: animation::Mark,
    theme: &'static Theme,
    reduced: bool,
    events: Receiver<Progress>,
    finished: bool,
    #[cfg(windows)]
    region: Option<WindowRegion>,
}

impl Progress {
    fn status(&self) -> (String, Option<f32>) {
        match self {
            Self::Checking | Self::Position(_) | Self::Target(_) | Self::Reduced => {
                ("Checking for updates…".into(), None)
            }
            Self::Downloading(n, Some(size)) if *size > 0 => {
                let fraction = *n as f32 / *size as f32;
                (
                    format!("Downloading update… {}%", 100 * n / size),
                    Some(fraction),
                )
            }
            Self::Downloading(..) => ("Downloading update…".into(), None),
            Self::Verifying => ("Verifying update…".into(), None),
            Self::Installing => ("Installing 1 of 1 updates…".into(), None),
            Self::Starting => ("Starting DraftNook…".into(), Some(1.)),
            Self::Failed => ("Update failed. Starting DraftNook…".into(), None),
        }
    }
}

// Native dragging needs the initial press rather than a drag threshold.
fn drag_window(ctx: &egui::Context) {
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

impl eframe::App for Splash {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if !cfg!(windows) {
            [0.; 4]
        } else {
            egui::Rgba::from(self.theme.surface_app).to_array()
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx();
        loop {
            match self.events.try_recv() {
                Ok(Progress::Position(reply)) => {
                    let _ = reply.send(ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)));
                }
                Ok(Progress::Target(v)) => self.target = Some(v),
                Ok(Progress::Reduced) => self.reduced = true,
                Ok(event) => self.progress = event,
                Err(TryRecvError::Disconnected) => {
                    self.finished = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        if !self.finished && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        ctx.request_repaint_after(Duration::from_millis(if self.reduced { 60 } else { 16 }));
        let ms = if self.reduced {
            0.
        } else {
            self.start.elapsed().as_secs_f32() * 1000.
        };
        let theme = self.theme;
        let p = ui.painter();
        let area = ui.max_rect();
        #[cfg(windows)]
        if let Some(region) = WindowRegion::new(area.size(), ctx.pixels_per_point())
            && self.region != Some(region)
        {
            if apply_window_region(_frame, region) {
                self.region = Some(region);
            } else {
                ctx.request_repaint();
            }
        }
        let center = |y: f32| area.center() + vec2(0., y - 160.);
        drag_window(ctx);
        p.rect(
            area,
            CORNER_RADIUS,
            theme.surface_app,
            (1., theme.border_subtle),
            egui::StrokeKind::Inside,
        );
        self.mark.paint(ui, theme, center(100.), ms);
        let (status, fraction) = self.progress.status();
        let version = match (&self.progress, &self.target) {
            (Progress::Starting, Some(v)) => format!("v{v}"),
            (Progress::Failed, _) | (_, None) => format!("v{VERSION}"),
            (_, Some(v)) => format!("v{VERSION} → v{v}"),
        };
        p.text(
            center(181.),
            Align2::CENTER_CENTER,
            "DraftNook",
            fonts::semibold(23.),
            theme.text_primary,
        );
        p.text(
            center(220.),
            Align2::CENTER_CENTER,
            status,
            fonts::medium(14.),
            theme.text_primary,
        );
        let track = Rect::from_center_size(center(244.), vec2(204., 5.));
        p.rect_filled(track, 3., theme.border_strong.gamma_multiply(0.35));
        let (offset, width) = animation::bar(ms, fraction, self.reduced);
        let fill = Rect::from_min_size(
            track.min + vec2(offset * track.width(), 0.),
            vec2(width * track.width(), track.height()),
        );
        p.rect_filled(fill, 3., theme.accent_line);
        p.text(
            center(274.),
            Align2::CENTER_CENTER,
            version,
            fonts::medium(12.),
            theme.text_muted,
        );
    }
}

// The worker owns all installation I/O. Disconnecting its channel closes this
// window, so a quick check never has to wait for an animation cycle.
pub(super) fn run<T: Send + 'static>(
    start: Instant,
    initial: Progress,
    position: Option<egui::Pos2>,
    work: impl FnOnce(&dyn Fn(Progress)) -> Result<T> + Send + 'static,
) -> Result<T> {
    let (tx, events) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let report = |e| {
            let _ = tx.send(e);
        };
        let result = work(&report);
        if result.is_err() {
            report(Progress::Failed);
            std::thread::sleep(Duration::from_millis(1300));
        }
        result
    });
    let theme = Settings::path()
        .and_then(|path| Settings::load(&path).ok())
        .unwrap_or_default()
        .theme
        .colors();
    let slot = Arc::new(Mutex::new(Some((initial, events))));
    // The native region shapes both Windows renderers. Paint an opaque
    // surface underneath the antialiased card so no white backing leaks through.
    #[cfg(windows)]
    let display = show(start, position, theme, &slot, true).or_else(|error| {
        if slot.lock().ok().is_some_and(|guard| guard.is_some()) {
            eprintln!("Startup OpenGL window unavailable ({error}); retrying with wgpu.");
            show(start, position, theme, &slot, false)
        } else {
            Err(error)
        }
    });
    #[cfg(not(windows))]
    let display = show(start, position, theme, &slot, false);
    if let Err(e) = display {
        eprintln!("Could not display the startup window: {e}");
    }
    worker
        .join()
        .map_err(|_| "Update worker stopped unexpectedly")?
}

type Slot = Arc<Mutex<Option<(Progress, Receiver<Progress>)>>>;

fn show(
    start: Instant,
    position: Option<egui::Pos2>,
    theme: &'static Theme,
    slot: &Slot,
    use_glow: bool,
) -> eframe::Result {
    let mut options = eframe::NativeOptions {
        centered: position.is_none(),
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([360., 320.])
            .with_resizable(false)
            .with_transparent(!cfg!(windows))
            .with_has_shadow(false)
            .with_decorations(false),
        ..Default::default()
    };
    if let Some(pos) = position {
        options.viewport = options.viewport.with_position(pos);
    }
    #[cfg(windows)]
    if use_glow {
        options.renderer = eframe::Renderer::Glow;
    }
    #[cfg(not(windows))]
    let _ = use_glow;
    let slot = Arc::clone(slot);
    eframe::run_native(
        "DraftNook Update",
        options,
        Box::new(move |cc| {
            let (progress, events) = slot
                .lock()
                .ok()
                .and_then(|mut guard| guard.take())
                .ok_or("Update progress channel unavailable")?;
            let ctx = &cc.egui_ctx;
            draftnook_ui::apply(ctx, theme, draftnook_text::INTER);
            Ok(Box::new(Splash {
                start,
                progress,
                target: None,
                theme,
                events,
                mark: animation::Mark::new(ctx),
                reduced: false,
                finished: false,
                #[cfg(windows)]
                region: None,
            }))
        }),
    )
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowRegion {
    width: i32,
    height: i32,
    diameter: i32,
}

#[cfg(any(windows, test))]
impl WindowRegion {
    fn new(size: egui::Vec2, pixels_per_point: f32) -> Option<Self> {
        let width = (size.x * pixels_per_point).round() as i32;
        let height = (size.y * pixels_per_point).round() as i32;
        let diameter = (2. * CORNER_RADIUS * pixels_per_point).round() as i32;
        (width > 0 && height > 0 && diameter > 0).then_some(Self {
            width,
            height,
            diameter,
        })
    }
}

/// Strip the DWM frame and clip the HWND itself, including on opaque wgpu surfaces.
#[cfg(windows)]
#[allow(unsafe_code)]
fn apply_window_region(frame: &eframe::Frame, region: WindowRegion) -> bool {
    use core::ffi::c_void;
    use core::mem::size_of_val;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_CLOAK, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongW, IsWindowVisible, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SetWindowLongW, SetWindowPos, WS_BORDER, WS_CAPTION, WS_POPUP,
        WS_THICKFRAME,
    };

    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return false;
    };
    let hwnd = win32.hwnd.get() as HWND;
    let corners = DWMWCP_DONOTROUND;
    let border = DWMWA_COLOR_NONE;
    let margins = MARGINS {
        cxLeftWidth: 0,
        cxRightWidth: 0,
        cyTopHeight: 0,
        cyBottomHeight: 0,
    };
    // SAFETY: `hwnd` is a live top-level Win32 window handle borrowed from `Frame`,
    // and each pointer passed to DWM points to a properly sized local value on the stack.
    unsafe {
        // eframe shows the HWND before the first OpenGL buffer swap. winit
        // also restores its own caption styles during that show. Keep the
        // window out of composition until we return after presentation.
        let cloak = |hidden: i32| {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK as u32,
                (&raw const hidden).cast(),
                size_of_val(&hidden) as u32,
            )
        };
        if IsWindowVisible(hwnd) == 0 {
            cloak(1);
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let borderless = (style & !(WS_CAPTION | WS_BORDER | WS_THICKFRAME)) | WS_POPUP;
        if borderless != style {
            SetWindowLongW(hwnd, GWL_STYLE, borderless as i32);
            SetWindowPos(
                hwnd,
                core::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corners as *const i32).cast::<c_void>(),
            size_of_val(&corners) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast::<c_void>(),
            size_of_val(&border) as u32,
        );

        // GDI excludes the lower and right edges of the rounding rectangle.
        let clip = CreateRoundRectRgn(
            0,
            0,
            region.width.saturating_add(1),
            region.height.saturating_add(1),
            region.diameter,
            region.diameter,
        );
        let clipped = !clip.is_null() && SetWindowRgn(hwnd, clip, 0) != 0;
        // Windows owns the region only after a successful SetWindowRgn.
        if !clipped && !clip.is_null() {
            DeleteObject(clip);
        }
        // Keep startup usable even if GDI cannot allocate the region.
        cloak(0);
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_region_tracks_monitor_scaling() {
        let size = vec2(360., 320.);
        for (scale, width, height, diameter) in [
            (1., 360, 320, 40),
            (1.25, 450, 400, 50),
            (1.5, 540, 480, 60),
            (2., 720, 640, 80),
        ] {
            assert_eq!(
                WindowRegion::new(size, scale),
                Some(WindowRegion {
                    width,
                    height,
                    diameter
                })
            );
        }
        assert_eq!(WindowRegion::new(egui::Vec2::ZERO, 1.), None);
    }

    #[test]
    fn drag_starts_only_on_the_primary_press_frame() {
        let ctx = egui::Context::default();
        let press = |button| egui::Event::PointerButton {
            pos: egui::pos2(150., 100.),
            button,
            pressed: true,
            modifiers: Default::default(),
        };
        let starts = |events| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| drag_window(ui.ctx()));
            let dragged = output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|c| matches!(c, ViewportCommand::StartDrag));
            output.drop_without_applying_deltas();
            dragged
        };
        assert!(!starts(vec![press(egui::PointerButton::Secondary)]));
        assert!(starts(vec![press(egui::PointerButton::Primary)]));
        assert!(!starts(vec![egui::Event::PointerMoved(egui::pos2(
            200., 120.
        ))]));
    }

    #[test]
    fn show_only_measurable_progress() {
        assert_eq!(
            Progress::Downloading(64, Some(100)).status(),
            ("Downloading update… 64%".into(), Some(0.64))
        );
        assert_eq!(Progress::Downloading(64, None).status().1, None);
        assert_eq!(
            Progress::Installing.status().0,
            "Installing 1 of 1 updates…"
        );
    }
}
