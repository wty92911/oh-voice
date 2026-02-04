use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub enum AppStatus {
    Idle,
    Recording,
    Processing,
    Error(String),
}

pub struct AppState {
    pub status: Arc<Mutex<AppStatus>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            status: Arc::new(Mutex::new(AppStatus::Idle)),
        }
    }

    pub fn set_status(&self, status: AppStatus) {
        let mut s = self.status.lock().unwrap();
        *s = status;
    }

    pub fn get_status(&self) -> AppStatus {
        self.status.lock().unwrap().clone()
    }
}
