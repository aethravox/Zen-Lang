// FZ — Motor de Físicas en Zen
// Cuerpos rígidos, gravedad y detección de colisiones AABB.

#[derive(Debug, Clone)]
pub struct RigidBody {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub mass: f64,
}

impl RigidBody {
    pub fn step(&mut self, gravity: f64, dt: f64) {
        self.vy += gravity * dt;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
    }
}

pub fn check_aabb(ax: i64, ay: i64, aw: i64, ah: i64, bx: i64, by: i64, bw: i64, bh: i64) -> bool {
    ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by
}
