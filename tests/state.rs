use atoman::State;
use std::{thread, time::Duration};
use tokio::time::timeout;

#[derive(Clone, Debug, Default, PartialEq)]
struct Data {
    count: i32,
}

#[tokio::test]
async fn lazy_init_set_and_get() {
    static STATE: State<Data> = State::new(|| Data { count: 10 });

    assert_eq!(STATE.get().count, 10);
    STATE.set(Data { count: 15 }).await;
    assert_eq!(STATE.get().count, 15);
    assert_eq!(STATE.get_cloned(), Data { count: 15 });
    assert_eq!(STATE.get_locked().await.count, 15);
}

#[tokio::test]
async fn guard_commits_on_drop() {
    let state = State::<Data>::default();

    state.lock().await.count = 20;
    assert_eq!(state.get().count, 20);

    // read-only guard publishes nothing and keeps the same allocation
    let before = state.get();
    assert!(!state.lock().await.is_modified());
    assert!(std::sync::Arc::ptr_eq(&before, &state.get()));
}

#[tokio::test]
async fn guard_cancel_sync_and_replace() {
    let state = State::from(5);

    let mut g = state.lock().await;
    *g = 6;
    assert!(g.is_modified());
    assert_eq!(*state.get(), 5, "readers see the old value until sync");
    g.sync();
    assert!(!g.is_modified());
    assert_eq!(*state.get(), 6);

    *g = 7;
    g.cancel();
    assert_eq!(*g, 6);

    g.replace(8);
    assert_eq!(*g, 8);
    drop(g);
    assert_eq!(*state.get(), 8);
}

#[tokio::test]
async fn sync_n_publishes_every_nth_call() {
    let state = State::from(0);
    let mut g = state.lock().await;

    *g += 1;
    g.sync_n(2); // call 0: published
    assert_eq!(*state.get(), 1);

    *g += 1;
    g.sync_n(2); // call 1: skipped
    assert_eq!(*state.get(), 1);

    *g += 1;
    g.sync_n(2); // call 2: published
    assert_eq!(*state.get(), 3);
}

#[tokio::test]
async fn writers_are_serialized_and_cancel_safe() {
    let state = State::from(0);
    let g = state.lock().await;

    // `set` waits for the guard; cancelling it must not leak the gate.
    assert!(
        timeout(Duration::from_millis(20), state.set(99))
            .await
            .is_err()
    );
    assert!(
        timeout(Duration::from_millis(20), state.get_locked())
            .await
            .is_err()
    );
    drop(g);

    assert_eq!(*state.get_locked().await, 0);
    state.set(1).await;
    assert_eq!(*state.get(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_updates_are_not_lost() {
    static STATE: State<u64> = State::new(|| 0);

    let tasks: Vec<_> = (0..64)
        .map(|_| {
            tokio::spawn(async {
                for _ in 0..50 {
                    *STATE.lock().await += 1;
                }
            })
        })
        .collect();
    for t in tasks {
        t.await.unwrap();
    }

    assert_eq!(*STATE.get(), 64 * 50);
}

#[tokio::test]
async fn clone_shares_the_value() {
    let a = State::from(1);
    let b = a.clone();

    a.set(2).await;
    assert_eq!(*b.get(), 2);
    *b.lock().await = 3;
    assert_eq!(*a.get(), 3);
}

#[test]
fn blocking_set_from_plain_thread() {
    static STATE: State<i32> = State::new(|| 1);

    thread::spawn(|| STATE.blocking_set(5)).join().unwrap();
    assert_eq!(*STATE.get(), 5);
    assert_eq!(STATE.to_string(), "5");
}
