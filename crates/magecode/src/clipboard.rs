//! Copy and paste, through the system clipboard where there is one.

/// Where copied text goes.
pub trait Clipboard {
    /// Returns false if other programs can't see the copied text.
    fn set(&mut self, text: &str) -> bool;
    fn get(&mut self) -> Option<String>;
}

pub struct SystemClipboard {
    system: Option<arboard::Clipboard>,
    /// The last text copied here, for when the system clipboard fails.
    local: Option<String>,
    /// Set while the system clipboard lacks the last copy, so that pasting
    /// doesn't return something older from it.
    local_is_newer: bool,
}

impl SystemClipboard {
    /// Connects to the desktop's clipboard. Without one, for example over SSH,
    /// this behaves like [`offline`](Self::offline).
    pub fn connect() -> Self {
        SystemClipboard {
            system: arboard::Clipboard::new().ok(),
            ..Self::offline()
        }
    }

    /// A clipboard that only works inside the editor.
    pub fn offline() -> Self {
        SystemClipboard {
            system: None,
            local: None,
            local_is_newer: false,
        }
    }
}

impl Clipboard for SystemClipboard {
    fn set(&mut self, text: &str) -> bool {
        self.local = Some(text.to_string());
        let shared = self
            .system
            .as_mut()
            .is_some_and(|system| system.set_text(text).is_ok());
        self.local_is_newer = !shared;
        shared
    }

    fn get(&mut self) -> Option<String> {
        match &mut self.system {
            Some(system) if !self.local_is_newer => match system.get_text() {
                Ok(text) => Some(text),
                // Empty, or holding something that isn't text.
                Err(arboard::Error::ContentNotAvailable) => None,
                Err(_) => self.local.clone(),
            },
            _ => self.local.clone(),
        }
    }
}
