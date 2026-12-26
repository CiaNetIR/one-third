use glam::{DQuat, DVec3};

/// A net force and moment about the centre of mass, both in the body frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wrench {
    /// Force in newtons.
    pub force: DVec3,
    /// Moment in newton metres.
    pub moment: DVec3,
}

/// Sums every load acting on an aircraft during one step.
///
/// Create one per step, let each subsystem add its loads, then hand it to
/// [`FlightModel::step`](crate::FlightModel::step). Gravity is applied by the
/// flight model and must not be added here.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ForceAccumulator {
    total: Wrench,
}

impl ForceAccumulator {
    /// Creates an accumulator with no loads.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a body-frame force through the centre of mass.
    pub fn add_force(&mut self, force_body: DVec3) {
        self.total.force += force_body;
    }

    /// Adds a pure body-frame moment.
    pub fn add_moment(&mut self, moment_body: DVec3) {
        self.total.moment += moment_body;
    }

    /// Adds a body-frame force at `arm_body`, measured from the centre of mass.
    ///
    /// The resulting moment is `arm × force`.
    pub fn add_force_at(&mut self, force_body: DVec3, arm_body: DVec3) {
        self.total.force += force_body;
        self.total.moment += arm_body.cross(force_body);
    }

    /// Adds a world-frame force through the centre of mass.
    pub fn add_world_force(&mut self, force_world: DVec3, attitude: DQuat) {
        self.total.force += attitude.conjugate() * force_world;
    }

    /// Adds an already combined force and moment.
    pub fn add_wrench(&mut self, wrench: Wrench) {
        self.total.force += wrench.force;
        self.total.moment += wrench.moment;
    }

    /// Returns the accumulated loads.
    pub fn total(&self) -> Wrench {
        self.total
    }

    /// Removes all loads so that the accumulator can be reused.
    pub fn clear(&mut self) {
        self.total = Wrench::default();
    }
}
