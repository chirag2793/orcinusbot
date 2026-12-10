#[derive(Debug, Clone, Default)]
pub struct BrowserInputState {
    pub last_pointer: Option<(u32, u32, u8)>,
    pub scroll_y: i32,
    pub total_key_events: u64,
}

impl BrowserInputState {
    pub fn record_pointer(&mut self, x: u32, y: u32, button: u8) {
        self.last_pointer = Some((x, y, button));
    }

    pub fn record_key(&mut self, _key: &str, _pressed: bool) {
        // Deliberately avoid retaining typed keystrokes in memory/state (SC-005).
        self.total_key_events = self.total_key_events.saturating_add(1);
    }

    pub fn record_scroll(&mut self, _dx: i32, dy: i32) {
        self.scroll_y = self.scroll_y.saturating_add(dy);
    }
}
