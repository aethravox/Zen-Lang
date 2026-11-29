// RZ — Red de Zen
// Descriptores de red y endpoints multiplataforma.

#[derive(Debug, Clone)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub protocol: String,
}

impl Endpoint {
    pub fn tcp(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            protocol: "TCP".to_string(),
        }
    }
}
