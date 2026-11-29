// 3DZ — Zen con 3D
// Grafo de escena 3D, cámara perspectiva y mallas básicas.

#[derive(Debug, Clone)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Debug, Clone)]
pub struct Scene3D {
    pub name: String,
    pub nodes: Vec<(String, Vec3)>,
}

impl Scene3D {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            nodes: Vec::new(),
        }
    }

    pub fn add_node(&mut self, label: impl Into<String>, pos: Vec3) {
        self.nodes.push((label.into(), pos));
    }
}
