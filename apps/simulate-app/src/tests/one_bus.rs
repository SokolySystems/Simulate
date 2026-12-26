//! Test aircraft with a single electrical bus, flap motor, pitot heat and lamp.

pub(crate) mod hangar;
mod roles;
pub(crate) mod steady;

pub(crate) use roles::{
    GEAR, IDLE_DEG, LANDING_LIGHT, STARTER_L, THROTTLE_L, THROTTLE_R, TO_DEG, WHEEL_BRAKE,
};

use std::sync::Arc;

use sim_aircraft_systems::{
    Checklist, ChecklistKind, Cockpit, CockpitEffect, Condition, Control, ControlId, ControlKind,
    Detent, Effects, Fault, FlightStart, Guard, GuardKind, Indicator, IndicatorKind, Installation,
    InstallationError, InstalledSystems, Item, Keeps, Lamp, LampColour, ModelWiring, Panel, Place,
    Role, ServoDemand, ServoReport, ServoState, Signal, SystemsInput, SystemsMaker, Travel,
};
use sim_core::{ControlWork, EngineStartMode, TICKS_PER_SECOND, TickSpan};

/// The battery switch: `off`, `on`.
pub(crate) const BATTERY: &str = "battery";
/// The breaker of the flap motor: `out`, `in`.
pub(crate) const FLAP_BREAKER: &str = "flap_motor";
/// The button that tests the lamp: `released`, and `pressed` while a hand holds it.
pub(crate) const TEST_BUTTON: &str = "lamp_test";
/// The flap lever: `up`, `down`.
pub(crate) const FLAPS: &str = "flaps";
/// The switch of the pitot heat, under a cover: `off`, `on`.
pub(crate) const PITOT_HEAT: &str = "pitot_heat";
/// Servo disconnect button and signal: `released`, `pressed`.
pub(crate) const DISCONNECT: &str = "servos.disconnect";
/// The knob that tunes, which has no ends.
pub(crate) const TUNING: &str = "tuning";
/// Every control, in the order of the panel.
pub(crate) const CONTROLS: [&str; 7] = [
    BATTERY,
    FLAP_BREAKER,
    TEST_BUTTON,
    FLAPS,
    PITOT_HEAT,
    DISCONNECT,
    TUNING,
];

/// The voltage of the bus; nothing while it is dead.
pub(crate) const BUS_VOLTS: &str = "bus.volts";
/// Whether the flap motor runs: `off`, `running`.
pub(crate) const FLAP_MOTOR: &str = "flap.motor";
/// The lamp under test: `dark`, `lit`.
pub(crate) const TEST_LAMP: &str = "lamp.test";
/// How often the systems saw the button go down.
pub(crate) const PRESSES: &str = "lamp.presses";
/// Where the flight model has the flaps, 0 up to 1 down.
pub(crate) const FLAP_POSITION: &str = "flaps.position";
/// How many steps the systems have made.
pub(crate) const STEPS: &str = "systems.steps";
/// How many steps the tuning knob was turned.
pub(crate) const TUNED: &str = "tuning.turned";
/// Every signal, in the order the systems tell them.
pub(crate) const SIGNALS: [&str; 8] = [
    BUS_VOLTS,
    FLAP_MOTOR,
    TEST_LAMP,
    PRESSES,
    FLAP_POSITION,
    STEPS,
    DISCONNECT,
    TUNED,
];

/// Taken from avionics: the height of the landing field, metres, which nothing is made of.
pub(crate) const FIELD_HEIGHT: &str = "field.height";
/// Taken from avionics: whether the lamp under test is to be lit, `no` or `yes`.
pub(crate) const LAMP_ASK: &str = "lamp.test.ask";
/// The attitude asked of the pitch servo that takes all its effort, degrees.
pub(crate) const FULL_PITCH_DEG: f64 = 20.0;
/// The steady effort of the yaw servo while its damper is at work.
pub(crate) const DAMPING: f64 = 0.125;

/// The fault that takes the battery away.
pub(crate) const DEAD_BATTERY: &str = "battery.dead";
/// The property of the flight model the flap motor holds.
pub(crate) const FLAP_COMMAND: &str = "fcs/flap-cmd-norm";
const FLAP_POSITION_PROPERTY: &str = "fcs/flap-pos-norm";

/// The bus with the battery on it, volts.
pub(crate) const BUS_V: f64 = 24.0;
/// How long the flap motor runs before its breaker trips, seconds.
pub(crate) const TRIPS_AFTER_S: f64 = 1.5;
/// Steps a second of the flight model the aircraft flies on.
const MODEL_HZ: u64 = 120;
const SOURCE: &str = "made up for the tests";

/// The time of `steps` steps of the flight model.
pub(crate) fn model_steps(steps: u64) -> TickSpan {
    TickSpan::from_ticks(TICKS_PER_SECOND / MODEL_HZ * steps)
}

/// Builds the systems of one aircraft.
pub(crate) struct OneBusMaker {
    aircraft: String,
    period: TickSpan,
    /// A property to read besides, for a model that does not have it.
    reads_besides: Option<&'static str>,
    /// What the running flap motor holds the flap command to.
    drives_to: f64,
    /// Why it cannot build the aircraft, when it cannot.
    cannot: Option<&'static str>,
    /// The step from which the systems tell the bus as a value that is not finite.
    breaks_at: Option<u64>,
}

impl OneBusMaker {
    /// The maker of the aircraft whose package has the id `aircraft`. Its systems step
    /// with every step of the flight model.
    pub(crate) fn of(aircraft: &str) -> Self {
        Self {
            aircraft: aircraft.to_owned(),
            period: model_steps(1),
            reads_besides: None,
            drives_to: 1.0,
            cannot: None,
            breaks_at: None,
        }
    }

    /// The same with systems that go wrong at their step number `step`: from then on they
    /// tell the bus as a value that is not finite.
    pub(crate) fn breaking_at_step(mut self, step: u64) -> Self {
        self.breaks_at = Some(step);
        self
    }

    /// The same with systems that step every `period`.
    pub(crate) fn stepping_every(mut self, period: TickSpan) -> Self {
        self.period = period;
        self
    }

    /// The same with systems that read the property `name` besides.
    pub(crate) fn reading(mut self, name: &'static str) -> Self {
        self.reads_besides = Some(name);
        self
    }

    /// The same with a flap motor that holds the flap command to `value`.
    pub(crate) fn driving_flaps_to(mut self, value: f64) -> Self {
        self.drives_to = value;
        self
    }

    /// The same, but it cannot build the aircraft, for the reason `why`.
    pub(crate) fn that_cannot(mut self, why: &'static str) -> Self {
        self.cannot = Some(why);
        self
    }
}

fn detents(places: &[(&str, bool)], rest: u8) -> Travel {
    Travel::Detents {
        places: places
            .iter()
            .map(|&(name, springs_back)| Detent {
                name: name.to_owned(),
                springs_back,
            })
            .collect(),
        rest,
    }
}

fn control(id: &str, kind: ControlKind, travel: Travel) -> Control {
    Control {
        id: id.to_owned(),
        label: id.to_uppercase(),
        kind,
        travel,
        guard: None,
        lamps: Vec::new(),
        role: None,
        source: SOURCE.to_owned(),
    }
}

fn indicator(id: &str, kind: IndicatorKind, shows: &str) -> Indicator {
    Indicator {
        id: id.to_owned(),
        label: id.to_uppercase(),
        kind,
        shows: shows.to_owned(),
        source: SOURCE.to_owned(),
    }
}

fn cockpit() -> Cockpit {
    let two = |low: &str, high: &str| detents(&[(low, false), (high, false)], 0);
    let springs = || detents(&[("released", false), ("pressed", true)], 0);
    let button = Control {
        lamps: vec![Lamp {
            caption: "TEST".to_owned(),
            colour: LampColour::White,
            shows: TEST_LAMP.to_owned(),
            lit_in: vec!["lit".to_owned()],
        }],
        ..control(TEST_BUTTON, ControlKind::Button, springs())
    };
    let flaps = Control {
        role: Some(Role::FlapLever),
        ..control(FLAPS, ControlKind::Lever, two("up", "down"))
    };
    let heat = Control {
        guard: Some(Guard {
            kind: GuardKind::Cover,
            keeps: Keeps::Every,
            shuts_to_rest: true,
        }),
        role: Some(Role::PitotHeat),
        ..control(PITOT_HEAT, ControlKind::Toggle, two("off", "on"))
    };
    let breaker = detents(&[("out", false), ("in", false)], 1);
    let motor_lamp = IndicatorKind::Lamp {
        colour: LampColour::Amber,
        lit_in: vec!["running".to_owned()],
    };
    let voltmeter = IndicatorKind::Gauge {
        least: 0.0,
        most: 32.0,
    };
    let mut controls = vec![
        control(BATTERY, ControlKind::Toggle, two("off", "on")),
        control(FLAP_BREAKER, ControlKind::Breaker, breaker),
        button,
        flaps,
        heat,
        control(DISCONNECT, ControlKind::Button, springs()),
        control(TUNING, ControlKind::Knob, Travel::Endless),
    ];
    controls.extend(roles::extra_controls());
    Cockpit {
        panels: vec![Panel {
            id: "main".to_owned(),
            title: "Main panel".to_owned(),
            controls,
            indicators: vec![
                indicator("voltmeter", voltmeter, BUS_VOLTS),
                indicator("flap_motor_lamp", motor_lamp, FLAP_MOTOR),
            ],
        }],
    }
}

fn signals() -> Vec<Signal> {
    vec![
        Signal::quantity(BUS_VOLTS, "V"),
        Signal::state(FLAP_MOTOR, &["off", "running"]),
        Signal::state(TEST_LAMP, &["dark", "lit"]),
        Signal::quantity(PRESSES, "1"),
        Signal::quantity(FLAP_POSITION, "1"),
        Signal::quantity(STEPS, "1"),
        Signal::state(DISCONNECT, &["released", "pressed"]),
        Signal::steps_turned(TUNED),
    ]
}

/// What the systems take, in their order.
fn takes() -> Vec<Signal> {
    vec![
        Signal::quantity(FIELD_HEIGHT, "m"),
        Signal::state(LAMP_ASK, &["no", "yes"]),
    ]
}

fn checklist() -> Checklist {
    Checklist {
        id: "before_start".to_owned(),
        title: "Before start".to_owned(),
        kind: ChecklistKind::Normal,
        items: vec![Item {
            call: "Battery".to_owned(),
            answer: "ON".to_owned(),
            done_when: Condition::Stands {
                control: BATTERY.to_owned(),
                at: "on".to_owned(),
            },
            control: Some(BATTERY.to_owned()),
            source: SOURCE.to_owned(),
            assumed: true,
        }],
    }
}

fn cannot(why: impl ToString) -> InstallationError {
    InstallationError::Maker(why.to_string())
}

impl SystemsMaker for OneBusMaker {
    fn builds(&self, aircraft: &str) -> bool {
        aircraft == self.aircraft
    }

    fn install(
        &self,
        _aircraft: &str,
        start: &FlightStart,
    ) -> Result<Installation, InstallationError> {
        if let Some(why) = self.cannot {
            return Err(cannot(why));
        }
        let cockpit = cockpit();
        let found = |name: &str| cockpit.find(name).ok_or_else(|| cannot(name));
        let plan = Plan {
            period: self.period,
            battery: found(BATTERY)?,
            breaker: found(FLAP_BREAKER)?,
            button: found(TEST_BUTTON)?,
            flaps: found(FLAPS)?,
            heat: found(PITOT_HEAT)?,
            disconnect: found(DISCONNECT)?,
            tuning: found(TUNING)?,
            drives_to: self.drives_to,
            breaks_at: self.breaks_at,
        };
        let mut positions = cockpit.at_rest();
        if start.engines == EngineStartMode::Running {
            // An aircraft that runs has its battery on and its thrust levers at idle.
            let on = ControlWork::ToDetent(1);
            cockpit
                .work(&mut positions, plan.battery, on)
                .map_err(cannot)?;
            roles::start_running(&cockpit, &mut positions).map_err(cannot)?;
        }
        let mut read = vec![FLAP_POSITION_PROPERTY.to_owned()];
        read.extend(self.reads_besides.map(str::to_owned));
        Ok(Installation {
            cockpit: Arc::new(cockpit),
            positions,
            checklists: Arc::from(vec![checklist()]),
            wiring: ModelWiring {
                read,
                set: vec![FLAP_COMMAND.to_owned()],
            },
            signals: Arc::from(signals()),
            takes: Arc::from(takes()),
            systems: Box::new(OneBus {
                plan: Arc::new(plan),
                battery_dead: false,
                steps: 0,
                presses: 0,
                pressed: false,
                load_s: 0.0,
                told: vec![None; SIGNALS.len()],
                servos: ServoReport::default(),
                by_hand: false,
            }),
        })
    }
}

/// What does not change in a flight.
struct Plan {
    period: TickSpan,
    battery: ControlId,
    breaker: ControlId,
    button: ControlId,
    flaps: ControlId,
    heat: ControlId,
    disconnect: ControlId,
    tuning: ControlId,
    drives_to: f64,
    breaks_at: Option<u64>,
}

/// The systems in a flight.
#[derive(Clone)]
struct OneBus {
    plan: Arc<Plan>,
    battery_dead: bool,
    steps: u64,
    presses: u64,
    /// The button as the last step found it.
    pressed: bool,
    /// How long the flap motor has run since its breaker was last out, seconds.
    load_s: f64,
    told: Vec<Option<f64>>,
    /// The servos, which hang on the bus.
    servos: ServoReport,
    /// The crew has taken the servos away.
    by_hand: bool,
}

impl OneBus {
    /// What follows from where the controls stand, after `passed_s` more seconds.
    fn settle(&mut self, input: &SystemsInput<'_>, effects: &mut Effects, passed_s: f64) {
        let plan = Arc::clone(&self.plan);
        let on = |control: ControlId| input.positions.detent(control) == Some(1);
        let powered = on(plan.battery) && !self.battery_dead;
        let pressed = on(plan.button);
        if pressed && !self.pressed {
            self.presses += 1;
        }
        self.pressed = pressed;
        if !on(plan.breaker) {
            self.load_s = 0.0;
        }
        let mut runs = powered && on(plan.breaker) && on(plan.flaps);
        if runs {
            self.load_s += passed_s;
        }
        if runs && self.load_s >= TRIPS_AFTER_S {
            effects.cockpit.push(CockpitEffect::Move {
                control: plan.breaker,
                to: Place::Detent(0),
            });
            runs = false;
        }
        if runs {
            effects.hold(0, plan.drives_to);
        }
        effects.protection.pitot_heat = powered && on(plan.heat);
        let asked = input.asked.value(1) == Some(1.0);
        let servos = input.asked.servos.unwrap_or_default();
        // A press holds until nothing more is asked of the servos.
        self.by_hand = on(plan.disconnect) || self.by_hand && servos != ServoDemand::default();
        let ready = powered && !self.by_hand;
        let servo = |effort: f64| {
            Some(ServoState {
                ready,
                failed: false,
                effort: ready.then_some(effort),
            })
        };
        self.servos = ServoReport {
            pitch: servo(
                servos
                    .pitch
                    .map_or(0.0, |pitch| pitch.attitude_deg / FULL_PITCH_DEG),
            ),
            yaw: servo(if servos.yaw_damper { DAMPING } else { 0.0 }),
            ..ServoReport::default()
        };
        let state = |is: bool| Some(f64::from(u8::from(is)));
        let broken = plan.breaks_at.is_some_and(|at| self.steps >= at);
        let bus_v = if broken { f64::NAN } else { BUS_V };
        self.told = vec![
            powered.then_some(bus_v),
            state(runs),
            state(powered && (pressed || asked)),
            Some(self.presses as f64),
            input.model.first().copied(),
            Some(self.steps as f64),
            state(self.by_hand),
            input.positions.turned(plan.tuning).map(f64::from),
        ];
    }
}

impl InstalledSystems for OneBus {
    fn period(&self) -> TickSpan {
        self.plan.period
    }

    fn begin(&mut self, input: &SystemsInput<'_>, effects: &mut Effects) {
        self.settle(input, effects, 0.0);
    }

    fn step(&mut self, input: &SystemsInput<'_>, effects: &mut Effects) {
        self.steps += 1;
        self.settle(input, effects, self.plan.period.as_seconds());
    }

    fn copy(&self) -> Box<dyn InstalledSystems> {
        Box::new(self.clone())
    }

    fn signals(&self) -> &[Option<f64>] {
        &self.told
    }

    fn servos(&self) -> Option<ServoReport> {
        Some(self.servos)
    }

    fn faults(&self) -> Vec<Fault> {
        vec![Fault {
            id: DEAD_BATTERY.to_owned(),
            name: "Battery dead".to_owned(),
            active: self.battery_dead,
        }]
    }

    fn switch_fault(&mut self, id: &str, active: bool) -> bool {
        let known = id == DEAD_BATTERY;
        if known {
            self.battery_dead = active;
        }
        known
    }
}
