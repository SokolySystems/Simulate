//! The program: its window, its fingers and its frames.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sim_glass::TouchPhase;
use sim_glass_link::DEFAULT_PORT;
use tracing::error;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::error::DisplayError;
use crate::session::{Session, Status};
use crate::sound::Sound;
use crate::stage::{Folders, Stage};

/// The mouse, among the fingers.
const MOUSE: u32 = u32::MAX;
/// The time between two frames.
const FRAME: Duration = Duration::from_micros(16_667);
/// Pixels of a trackpad for a row of a mouse wheel.
const ROW_PX: f64 = 24.0;

/// Names the folder flight data is logged to. Without it none is.
const DATA_LOG: &str = "SIM3X_DATA_LOG";

/// Shows the display until its window is closed. With the environment variable
/// `SIM3X_DATA_LOG` naming a folder, the data of every flight is logged to a file in it.
///
/// # Errors
///
/// When there is no window, no graphics processor or no lettering to show it with.
pub fn run() -> Result<(), DisplayError> {
    let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from);
    let library = home.join("Library");
    let folder = library.join("Application Support/Sim3X Display");
    if let Err(error) = std::fs::create_dir_all(&folder) {
        tracing::warn!(%error, "nothing will be kept for the next time");
    }
    let pictures = folder.join("Screenshots");
    let mut session = Session::begin(folder, DEFAULT_PORT);
    if let Some(folder) = std::env::var_os(DATA_LOG) {
        session.log_to(PathBuf::from(folder));
    }
    let mut app = App {
        session,
        sound: Sound::new(),
        tiles: library.join("Caches/Sim3X Display/tiles"),
        pictures,
        stage: None,
        cursor: [0.0; 2],
        pressed: false,
        linked: false,
        active: true,
        began: Instant::now(),
        due: Instant::now(),
        failure: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}

struct App {
    session: Session,
    sound: Sound,
    tiles: PathBuf,
    /// Where pictures of the screen are saved.
    pictures: PathBuf,
    stage: Option<Stage>,
    cursor: [f64; 2],
    pressed: bool,
    /// A simulator was shown in the last frame.
    linked: bool,
    /// The system lets the display draw.
    active: bool,
    began: Instant,
    /// When the next frame is due.
    due: Instant,
    /// Why it stopped, if it had to.
    failure: Option<DisplayError>,
}

fn attributes() -> WindowAttributes {
    let window = Window::default_attributes().with_title("Sim3X Display");
    #[cfg(not(target_os = "ios"))]
    let window = window.with_inner_size(winit::dpi::LogicalSize::new(1_120.0, 880.0));
    #[cfg(target_os = "ios")]
    let window = {
        use winit::platform::ios::{ScreenEdge, ValidOrientations, WindowAttributesExtIOS};
        window
            .with_valid_orientations(ValidOrientations::Landscape)
            .with_prefers_status_bar_hidden(true)
            .with_prefers_home_indicator_hidden(true)
            // The knobs are near the edges, where the system listens for its own gestures.
            .with_preferred_screen_edges_deferring_system_gestures(ScreenEdge::ALL)
    };
    window
}

/// Keeps a tablet from going dark while nobody touches it.
#[cfg(target_os = "ios")]
fn stay_awake() {
    if let Some(main) = objc2::MainThreadMarker::new() {
        objc2_ui_kit::UIApplication::sharedApplication(main).setIdleTimerDisabled(true);
    }
}

#[cfg(not(target_os = "ios"))]
const fn stay_awake() {}

impl App {
    fn stop(&mut self, event_loop: &ActiveEventLoop, why: DisplayError) {
        error!(error = &why as &dyn std::error::Error, "the display stops");
        self.failure = Some(why);
        event_loop.exit();
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        self.session.step();
        self.sound.follow(&self.session);
        let Some(stage) = &mut self.stage else {
            return;
        };
        let linked = matches!(self.session.status(), Status::Linked { .. });
        if linked && !self.linked && self.session.shown().is_some() {
            stage.show_panel();
            self.linked = true;
        } else if !linked {
            self.linked = false;
        }
        stage.hold(&mut self.session);
        if let Some(charts) = self.session.new_charts() {
            stage.use_charts(charts);
        }
        if let Err(error) = stage.draw(&self.session) {
            self.stop(event_loop, error);
        }
    }

    fn finger(&mut self, id: u32, phase: TouchPhase, at: [f64; 2]) {
        let now = self.began.elapsed();
        if let Some(stage) = &mut self.stage {
            stage.finger(&mut self.session, (id, phase, at), now);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.active = true;
        if self.stage.is_none() {
            let stage = event_loop
                .create_window(attributes())
                .map_err(DisplayError::from)
                .and_then(|window| {
                    let folders = Folders {
                        tiles: self.tiles.clone(),
                        pictures: self.pictures.clone(),
                    };
                    Stage::new(Arc::new(window), folders)
                });
            match stage {
                Ok(stage) => self.stage = Some(stage),
                Err(error) => return self.stop(event_loop, error),
            }
            stay_awake();
        }
    }

    /// Asks for the next frame when it is due. A tablet's system does not hear a frame ask
    /// for the next one while it is drawn.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.active && self.due <= now {
            self.due = (self.due + FRAME).max(now);
            if let Some(stage) = &self.stage {
                stage.go_on();
            }
        }
        event_loop.set_control_flow(if self.active {
            ControlFlow::WaitUntil(self.due)
        } else {
            ControlFlow::Wait
        });
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // A tablet's system ends programs that draw while they are put away.
        self.active = false;
        self.sound.rest();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested if self.active => self.frame(event_loop),
            WindowEvent::Touch(touch) => {
                let phase = match touch.phase {
                    winit::event::TouchPhase::Started => TouchPhase::Down,
                    winit::event::TouchPhase::Moved => TouchPhase::Move,
                    winit::event::TouchPhase::Ended => TouchPhase::Up,
                    winit::event::TouchPhase::Cancelled => TouchPhase::Cancel,
                };
                // Few fingers fit on it at a time, and their low bits differ.
                let id = (touch.id & u64::from(u32::MAX >> 1)) as u32;
                self.finger(id, phase, touch.location.into());
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.into();
                if self.pressed {
                    self.finger(MOUSE, TouchPhase::Move, self.cursor);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.pressed = state == ElementState::Pressed;
                let phase = if self.pressed {
                    TouchPhase::Down
                } else {
                    TouchPhase::Up
                };
                self.finger(MOUSE, phase, self.cursor);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let rows = match delta {
                    MouseScrollDelta::LineDelta(_, rows) => f64::from(rows),
                    MouseScrollDelta::PixelDelta(by) => by.y / ROW_PX,
                };
                if let Some(stage) = &mut self.stage {
                    stage.scroll(&mut self.session, self.cursor, rows);
                }
            }
            _ => {}
        }
    }
}
