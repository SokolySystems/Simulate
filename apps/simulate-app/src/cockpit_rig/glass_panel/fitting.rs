//! Building the panel, which a browser finishes some frames after it was asked for.

use std::cell::RefCell;
use std::rc::Rc;

use sim3x_panel::{Panel, PanelError};
use tracing::error;

/// The avionics have been on this long when a flight begins in the air: the crew passed
/// the start-up page long before.
const STARTED_LONG_AGO_S: f64 = 300.0;

/// The panel of the aircraft flown, if it has one.
#[derive(Default)]
pub(in crate::cockpit_rig) enum Fitting {
    /// None was asked for.
    #[default]
    None,
    /// It is being built.
    Building(Rc<RefCell<Option<Panel>>>),
    /// It is there.
    Fitted(Box<Panel>),
    /// It could not be built, which was logged.
    Failed,
}

impl Fitting {
    /// Asks for a panel whose avionics have been on for `uptime_s` seconds, once.
    pub(in crate::cockpit_rig) fn ask(&mut self, device: &wgpu::Device, uptime_s: f64) {
        if matches!(self, Self::None) {
            let done = Rc::new(RefCell::new(None));
            *self = Self::Building(Rc::clone(&done));
            let device = device.clone();
            run(async move {
                match switch_on(&device, uptime_s).await {
                    Ok(panel) => *done.borrow_mut() = Some(panel),
                    Err(error) => error!(%error, "the glass panel cannot be drawn"),
                }
            });
        }
        if let Self::Building(building) = self {
            let built = building.borrow_mut().take();
            if let Some(panel) = built {
                *self = Self::Fitted(Box::new(panel));
            } else if Rc::strong_count(building) == 1 {
                *self = Self::Failed;
            }
        }
    }

    pub(in crate::cockpit_rig) fn panel(&self) -> Option<&Panel> {
        match self {
            Self::Fitted(panel) => Some(panel),
            _ => None,
        }
    }

    pub(in crate::cockpit_rig) fn panel_mut(&mut self) -> Option<&mut Panel> {
        match self {
            Self::Fitted(panel) => Some(panel),
            _ => None,
        }
    }
}

async fn switch_on(device: &wgpu::Device, uptime_s: f64) -> Result<Panel, PanelError> {
    let mut panel = Panel::new(device).await?;
    if uptime_s > STARTED_LONG_AGO_S {
        panel.pass_startup();
    }
    Ok(panel)
}

#[cfg(not(target_arch = "wasm32"))]
fn run(building: impl Future<Output = ()> + 'static) {
    pollster::block_on(building);
}

#[cfg(target_arch = "wasm32")]
fn run(building: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(building);
}
