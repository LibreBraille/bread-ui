//! Running an app's screens on the reader.
use crate::ui::{Screen, Timer, Ui};
use bread_app::{App, Error, Flow, Loop, Result, TimerId, Token, Wake};
use std::collections::HashMap;
use std::io::Read;
use std::os::unix::net::UnixStream;

/// Show `base` as the app's bottom screen and run until a callback quits. `state` is the app's
/// own data, handed to every screen and callback. What other threads send ([`crate::Sender`],
/// [`crate::Ctx::spawn`]) wakes the loop at once.
pub fn run<A: 'static>(app: App, mut state: A, base: impl Screen<A> + 'static) -> Result<()> {
    let mut lp = Loop::new(app);
    let mut ui: Ui<A> = Ui::new();
    let mut timers: HashMap<TimerId, Timer<A>> = HashMap::new();
    let (wake, mut woken) = UnixStream::pair().map_err(|e| Error(format!("wake-up socket: {e}")))?;
    for end in [&wake, &woken] { end.set_nonblocking(true).map_err(|e| Error(format!("wake-up socket: {e}")))?; }
    ui.set_waker(wake);
    lp.watch(&woken, Token(0));
    ui.start(lp.app(), &mut state, base)?;
    schedule(&mut lp, &mut ui, &mut timers);
    lp.run(|lp, wake| {
        match wake {
            Wake::Event(event) => ui.event(lp.app(), &mut state, event)?,
            Wake::Input(input) => ui.input(lp.app(), &mut state, input)?,
            Wake::Timer(id) => { if let Some(run) = timers.remove(&id) { ui.timer(lp.app(), &mut state, run)?; } }
            Wake::Readable(_) => {
                let mut drained = [0u8; 64];
                while matches!(woken.read(&mut drained), Ok(n) if n > 0) {}
                ui.receive(lp.app(), &mut state)?;
            }
        }
        schedule(lp, &mut ui, &mut timers);
        Ok(if ui.quitting() { Flow::Quit } else { Flow::Continue })
    })?;
    lp.into_app().close()
}

fn schedule<A: 'static>(lp: &mut Loop, ui: &mut Ui<A>, timers: &mut HashMap<TimerId, Timer<A>>) {
    for (delay, run) in ui.take_timers() { timers.insert(lp.after(delay), run); }
}
