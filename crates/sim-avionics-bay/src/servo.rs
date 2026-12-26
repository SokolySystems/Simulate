//! What a set of avionics asks of the autopilot's servos, and what they tell it.

/// What the servos are to do until the next step. The default leaves the controls to the
/// pilot.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ServoDemand {
    /// The roll servo; released when `None`.
    pub roll: Option<AxisDemand>,
    /// The pitch servo; released when `None`.
    pub pitch: Option<AxisDemand>,
    /// The trim motor takes the load off the pitch servo.
    pub auto_trim: bool,
    /// The yaw damper is to work. The aircraft flies it, as it flies the attitudes; one
    /// without a yaw servo leaves it.
    pub yaw_damper: bool,
    /// The buttons the crew holds on the yoke.
    pub yoke: YokeButtons,
}

/// One servo at work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisDemand {
    /// The attitude to fly, degrees: bank to the right, or the nose up.
    pub attitude_deg: f64,
    /// The servo's share of the control, from zero, released, to one, clutched in. Between
    /// the two it pushes against the pilot's hand, which can overcome it. The clutch of one
    /// that is clutched in slips under a hand that holds the control far from its centre.
    pub share: f64,
}

/// The buttons on the yoke that are wired to the servos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct YokeButtons {
    /// The autopilot disconnect button is held, which keeps the power from the servos and
    /// the trim motor, whatever is asked of them.
    pub disconnect: bool,
    /// Where the electric trim switch is held.
    pub trim: TrimSwitch,
}

/// The electric trim switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrimSwitch {
    /// Let go.
    #[default]
    Released,
    /// Held nose up.
    NoseUp,
    /// Held nose down.
    NoseDown,
}

/// What the servos tell the avionics, axis by axis: `None` where no such servo is fitted.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ServoReport {
    /// The roll servo.
    pub roll: Option<ServoState>,
    /// The pitch servo.
    pub pitch: Option<ServoState>,
    /// The servo of the yaw damper.
    pub yaw: Option<ServoState>,
    /// The motor of the pitch trim.
    pub trim: Option<ServoState>,
}

/// How one servo is. The default is one without power.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ServoState {
    /// It has power, has tested itself and can engage. Where the crew takes it away with a
    /// button of the aircraft's own, this is false until nothing more is asked of it, and
    /// the signal of that button reads pressed in every reading in which it is: avionics
    /// tell a disconnection by hand from a loss by that, however short the press was.
    pub ready: bool,
    /// It has failed.
    pub failed: bool,
    /// Steady effort as a share of the servo's limit, to the right or nose up positive.
    /// `None` where nothing measures it.
    pub effort: Option<f64>,
}
