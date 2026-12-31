use super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

impl Session {
    /// Accept the first binary message of an already authorized WebSocket.
    /// The wake callback may run on any thread. Have it notify the UI
    /// thread to call [Self::wake]. It must not block or reenter the UI.
    /// Send the initial [Self::take_messages] before waiting for more input.
    pub fn accept(
        hello: &[u8],
        title: &str,
        build: impl FnOnce(&mut Ui),
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let Input::Hello(size, scale, features, language) = parse(hello)? else {
            return Err(invalid());
        };
        catch_unwind(AssertUnwindSafe(|| {
            let mut app = App::new(build);
            app.set_waker(wake);
            Self::new(app, title, size, scale, features, language)
        }))
        .map_err(|_| io::Error::other("page construction panicked"))
    }

    /// Process the next binary message. An error ends the session.
    pub fn receive(&mut self, message: &[u8]) -> io::Result<()> {
        self.enter(|s| {
            if !s.dispatch(parse(message)?)? {
                s.ended = true;
            }
            Ok(())
        })
    }

    /// Request a browser frame after the UI wake callback runs.
    pub fn wake(&mut self) {
        if !self.ended {
            self.request();
        }
    }

    /// Run a host action between messages. This can also install a custom
    /// text system immediately after accepting the page.
    pub fn update<R>(&mut self, action: impl FnOnce(&mut App) -> R) -> io::Result<R> {
        self.enter(|s| {
            s.app.flush();
            let result = action(&mut s.app);
            s.app.flush();
            s.apply_requests();
            s.schedule();
            Ok(result)
        })
    }

    /// Send every returned buffer as a separate binary message in order.
    /// Drain after accept, receive, update and wake, including a final close.
    pub fn take_messages(&mut self) -> Vec<Vec<u8>> {
        self.dom.messages.drain(..).map(|m| m.0).collect()
    }

    pub fn is_closed(&self) -> bool {
        self.ended
    }

    fn enter<R>(&mut self, run: impl FnOnce(&mut Self) -> io::Result<R>) -> io::Result<R> {
        if self.ended {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let result = catch_unwind(AssertUnwindSafe(|| run(self))).unwrap_or_else(|_| {
            self.app.mark_failed();
            Err(io::Error::other("page callback panicked"))
        });
        if result.is_err() {
            self.ended = true;
            self.dom.messages.clear();
        }
        result
    }
}

fn parse(message: &[u8]) -> io::Result<Input> {
    if message.len() > MAX_MESSAGE_BYTES {
        return Err(invalid());
    }
    Input::parse(message)
}
