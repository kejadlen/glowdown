use std::ops::ControlFlow;
use std::time::Duration;
use std::time::Instant;

/// Call `tick` with 0, 1, 2, ... once per `period`, until it breaks, and return what it broke
/// with.
///
/// If a tick runs more than half a period late, start a fresh schedule rather than rushing to
/// catch up, and tell `on_rebase` how far behind it fell.
pub fn run<B>(
    mut tick: impl FnMut(u64) -> ControlFlow<B>,
    period: Duration,
    mut on_rebase: impl FnMut(Duration),
    clock: impl Fn() -> Instant,
    mut sleep: impl FnMut(Duration),
) -> B {
    let mut next_at = clock();
    let mut k = 0;
    loop {
        if let ControlFlow::Break(b) = tick(k) {
            return b;
        }
        k = k.saturating_add(1);
        next_at = next_at.checked_add(period).unwrap_or(next_at);
        let now = clock();
        let lag = now.saturating_duration_since(next_at);
        if lag.is_zero() {
            sleep(next_at.saturating_duration_since(now));
        } else if lag.saturating_mul(2) > period {
            on_rebase(lag);
            next_at = clock();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn sleeps_to_the_schedule_and_rebases_when_far_behind() {
        let now = Cell::new(Instant::now());
        let ms = Duration::from_millis;
        // How long each tick's work takes.
        let work = [ms(10), ms(60), ms(10), ms(160), ms(10), ms(150)];
        let slept = RefCell::new(Vec::new());
        let mut rebased = Vec::new();
        let ticks = run(
            |k| {
                let Some(&took) = work.get(k as usize) else {
                    return ControlFlow::Break(k);
                };
                now.set(now.get() + took);
                ControlFlow::Continue(())
            },
            ms(100),
            |lag| rebased.push(lag),
            || now.get(),
            |d| {
                slept.borrow_mut().push(d);
                now.set(now.get() + d);
            },
        );
        // 10 ms of work leaves 90 to sleep; 60 leaves 40; 160 is 60 late, so it rebases. 150 is
        // 50 late, which isn't more than half a period, so it neither sleeps nor rebases.
        assert_eq!(ticks, 6);
        assert_eq!(*slept.borrow(), [ms(90), ms(40), ms(90), ms(90)]);
        assert_eq!(rebased, [ms(60)]);
    }
}
