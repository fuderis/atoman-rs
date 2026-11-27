use atoman::SharedMap;
use std::{sync::Arc, time::Duration};
use tokio::{sync::RwLock, task::JoinSet, time::sleep};

struct Session {
    token: String,
    actions: u64,
}

// Global map, no `LazyLock` wrapper needed. The value carries its own lock,
// because it is mutated across `.await`.
static SESSIONS: SharedMap<u64, Arc<RwLock<Session>>> = SharedMap::new();

#[tokio::main]
async fn main() {
    for id in 0..100 {
        let token = format!("token_{id}");
        SESSIONS.insert(id, Arc::new(RwLock::new(Session { token, actions: 0 })));
    }

    let mut tasks = JoinSet::new();
    for id in 0..100 {
        tasks.spawn(async move {
            // Clone the `Arc` out: a map reference must not live across `.await`.
            let session = SESSIONS.get(&id).map(|s| Arc::clone(s.value()));

            if let Some(session) = session {
                let mut session = session.write().await;
                sleep(Duration::from_millis(10)).await;
                session.actions += 1;
            }
        });
    }
    while let Some(res) = tasks.join_next().await {
        res.unwrap();
    }

    for id in 0..100 {
        let session = SESSIONS.get(&id).map(|s| Arc::clone(s.value())).unwrap();
        let session = session.read().await;
        assert_eq!(session.actions, 1);
        assert_eq!(session.token, format!("token_{id}"));
    }

    println!("{} sessions updated independently", SESSIONS.len());
}
