//! Kind-17 callback cursor (0x483c20). Rendering never advances this clock.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub frame: usize,
    pub wrapped: bool,
}

impl Step {
    /// Native catch_event reports function presence, ignoring its Lua result.
    pub fn sample(self, handler_present: bool) -> Option<usize> {
        (!(self.wrapped && handler_present)).then_some(self.frame)
    }
}

pub struct Route {
    length: usize,
    frame: usize,
}

impl Route {
    pub fn new(length: usize) -> Result<Self, String> {
        if length < 2 {
            return Err("flyby route needs a basis and a sample".into());
        }
        Ok(Self { length, frame: 0 })
    }

    /// Reset the stored frame BEFORE calling Lua, retaining the local index.
    pub fn advance(&mut self) -> Step {
        let frame = self.frame + 1;
        let wrapped = frame == self.length;
        self.frame = if wrapped { 0 } else { frame };
        Step { frame, wrapped }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flyby_wrap_precedes_catch_and_presence_skips_only_that_sample() {
        for handled in [false, true] {
            let mut route = Route::new(3).unwrap();
            assert_eq!(route.advance().sample(handled), Some(1));
            assert_eq!(route.advance().sample(handled), Some(2));
            let end = route.advance();
            assert!(end.wrapped);
            assert_eq!(route.frame, 0);
            assert_eq!(end.sample(handled), (!handled).then_some(3));
            assert_eq!(route.advance().sample(handled), Some(1));
        }
    }
}
