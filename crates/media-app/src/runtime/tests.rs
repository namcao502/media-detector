use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use super::Runtime;

#[derive(Default)]
struct Seen {
    items: Vec<u32>,
    stream_done: Option<(usize, Option<&'static str>)>,
    ran: Option<Option<u32>>,
    panicked: Option<Option<u32>>,
}

impl Seen {
    fn is_complete(&self) -> bool {
        self.stream_done.is_some() && self.ran.is_some() && self.panicked.is_some()
    }
}

#[test]
fn results_arrive_in_order_and_a_panic_is_none() {
    let runtime = Runtime::<Seen>::new().expect("runtime");
    let (woken, wakes) = channel();
    runtime.wake_with(move || {
        // The test may be over already.
        let _ = woken.send(());
    });
    runtime.stream(
        |sender| async move {
            for item in 0..500 {
                sender.send(item).expect("receiver alive");
                if item % 100 == 0 {
                    tokio::task::yield_now().await;
                }
            }
            "done"
        },
        |seen, batch| seen.items.extend(batch),
        |seen, result| seen.stream_done = Some((seen.items.len(), result)),
    );
    runtime.run(async { 7 }, |seen, result| seen.ran = Some(result));
    runtime.run(async { panic!("expected by the test") }, |seen, result| {
        seen.panicked = Some(result);
    });

    let mut seen = Seen::default();
    let start = Instant::now();
    while !seen.is_complete() && start.elapsed() < Duration::from_secs(5) {
        // Waits to be woken, as the window does.
        let _ = wakes.recv_timeout(Duration::from_secs(5));
        for update in runtime.updates() {
            update(&mut seen);
        }
    }
    runtime.shutdown();

    assert_eq!(seen.items, (0..500).collect::<Vec<_>>());
    assert_eq!(seen.stream_done, Some((500, Some("done"))));
    assert_eq!(seen.ran, Some(Some(7)));
    assert_eq!(seen.panicked, Some(None));
}
