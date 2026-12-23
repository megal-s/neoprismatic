use glam::{IVec3, Vec3A};

/// Ray pointing in a direction.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    /// Current position of the ray.
    pub position: Vec3A,
    /// Direction the ray is travelling in.
    /// 
    /// This value is expected to be normalized.
    pub direction: Vec3A,
}

impl Ray {
    /// Creates a new ray.
    /// 
    /// `direction` is expected to be normalized.
    pub fn new(position: Vec3A, direction: Vec3A) -> Self {
        Self {
            position,
            direction,
        }
    }
}

impl From<OriginRay> for Ray {
    fn from(value: OriginRay) -> Self {
        Self {
            position: value.current_position(),
            direction: value.ray.direction,
        }
    }
}

impl From<GridRay> for Ray {
    fn from(value: GridRay) -> Self {
        Self {
            position: value.ray.current_position(),
            direction: value.ray.ray.direction,
        }
    }
}

/// Ray that tracks its distance from its origin.
#[derive(Clone, Copy, Debug)]
pub struct OriginRay {
    /// Origin ray.
    pub ray: Ray,
    /// Distance at which the current ray position lies.
    pub distance: f32,
}

impl OriginRay {
    /// Creates a new ray.
    /// 
    /// `direction` is expected to be normalized.
    pub fn new(origin: Vec3A, direction: Vec3A) -> Self {
        Self {
            ray: Ray::new(origin, direction),
            distance: 0.,
        }
    }

    /// Returns the position at which this ray originated.
    pub fn origin_position(self) -> Vec3A {
        self.ray.position
    }

    /// Returns the current position of this ray.
    pub fn current_position(self) -> Vec3A {
        self.ray.position + self.ray.direction * self.distance
    }

    /// Returns the direction this ray is travelling along.
    pub fn direction(self) -> Vec3A {
        self.ray.direction
    }
}

impl From<Ray> for OriginRay {
    fn from(value: Ray) -> Self {
        Self {
            ray: value,
            distance: 0.,
        }
    }
}

impl From<GridRay> for OriginRay {
    fn from(value: GridRay) -> Self {
        value.ray
    }
}

/// Ray capable of stepping through an integer aligned grid.
#[doc(alias = "BlockRay")]
#[derive(Clone, Debug)]
pub struct GridRay {
    /// Ray at which this ray originates from.
    ray: OriginRay,
    /// Current grid position the ray is located at.
    grid_position: IVec3,
    /// Normal at which we intersected the current grid position.
    ///
    /// Example; if we move from `[0,0,0]` to `[1,0,0]`, this will be `[-1,0,0]`.
    normal: IVec3,
    /// Direction to apply to each axis when stepping.
    step: IVec3,
    /// Amount to increase the bound by on each axis when stepping.
    delta: Vec3A,
    /// Ray distance at which we step through the grid on each axis. 
    bound: Vec3A,
}

impl GridRay {
    /// Creates a new ray.
    /// 
    /// `direction` is expected to be normalized.
    pub fn new(origin: Vec3A, direction: Vec3A) -> Self {
        const MIN_VECTOR: f32 = 0.00001;
                let delta = direction.map(|x| if x == 0. { MIN_VECTOR } else { x } ).normalize();
        let step = delta.signum();

        let grid_position = origin.floor();
        let bound = Vec3A::new(
            Self::max(origin.x, grid_position.x, step.x, delta.x),
            Self::max(origin.y, grid_position.y, step.y, delta.y),
            Self::max(origin.z, grid_position.z, step.z, delta.z),
        );

        Self {
            ray: OriginRay::new(origin, direction),
            grid_position: grid_position.as_ivec3(),
            step: step.as_ivec3(),
            delta: step / delta,
            bound,
            normal: IVec3::ZERO,
        }
    }

    /// Advances the ray, stepping through one grid space.
    pub fn step(&mut self) {
        if self.bound.x < self.bound.y && self.bound.x < self.bound.z {
            self.ray.distance = self.bound.x;
            self.grid_position.x += self.step.x;
            self.bound.x += self.delta.x;
            self.normal = IVec3::X * -self.step;
            return;
        }
        if self.bound.y < self.bound.z {
            self.ray.distance = self.bound.y;
            self.grid_position.y += self.step.y;
            self.bound.y += self.delta.y;
            self.normal = IVec3::Y * -self.step;
            return;
        }
        self.ray.distance = self.bound.z;
        self.grid_position.z += self.step.z;
        self.bound.z += self.delta.z;
        self.normal = IVec3::Z * -self.step;
    }

    /// Returns the position at which this ray originated.
    pub fn origin_position(self) -> Vec3A {
        self.ray.origin_position()
    }

    /// Returns the current position of this ray.
    pub fn current_position(self) -> Vec3A {
        self.ray.current_position()
    }

    /// Returns the direction this ray is travelling along.
    pub fn direction(self) -> Vec3A {
        self.ray.direction()
    }
    
    /// Computes the maximum bound for a single axis.
    fn max(x: f32, grid_x: f32, step: f32, delta: f32) -> f32 {
        ((grid_x + (if step > 0. { 1. } else { 0. })) - x) / delta
    }
}

impl From<Ray> for GridRay {
    fn from(value: Ray) -> Self {
        Self::new(value.position, value.direction)
    }
}

impl From<OriginRay> for GridRay {
    fn from(value: OriginRay) -> Self {
        Self::new(value.current_position(), value.ray.direction)
    }
}