use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::event::{
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;

static ENHANCED: AtomicBool = AtomicBool::new(false);

pub fn enhance() -> io::Result<()> {
    if crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false) {
        execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )?;
        ENHANCED.store(true, Ordering::Relaxed);
        run_first_on_panic(restore);
    }
    Ok(())
}

fn run_first_on_panic(first: fn()) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        first();
        previous(info);
    }));
}

pub fn restore() {
    if ENHANCED.swap(false, Ordering::Relaxed) {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
}

pub fn newline() -> &'static str {
    if ENHANCED.load(Ordering::Relaxed) {
        "shift+enter"
    } else {
        "alt+enter"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ORDER: Mutex<Vec<&str>> = Mutex::new(Vec::new());

    fn note(what: &'static str) {
        ORDER.lock().unwrap_or_else(|e| e.into_inner()).push(what);
    }

    #[test]
    fn the_restore_hook_runs_ahead_of_a_terminal_started_again() {
        let original = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| note("first terminal")));
        run_first_on_panic(|| note("keyboard"));
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            note("second terminal");
            previous(info);
        }));
        run_first_on_panic(|| note("keyboard"));
        let _ = std::panic::catch_unwind(|| panic!("a test panic"));
        std::panic::set_hook(original);
        let order = ORDER.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(
            order,
            ["keyboard", "second terminal", "keyboard", "first terminal"]
        );
    }
}
