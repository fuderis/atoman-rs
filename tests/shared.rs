use atoman::{SharedMap, SharedSet};
use std::{sync::Arc, thread};
use tokio::sync::RwLock;

#[test]
fn map_basic_operations() {
    static MAP: SharedMap<u32, String> = SharedMap::new();

    assert!(MAP.is_empty());
    assert_eq!(MAP.insert(1, "a".into()), None);
    assert_eq!(MAP.insert(1, "b".into()), Some("a".into()));
    assert!(MAP.contains_key(&1));
    assert_eq!(*MAP.get(&1).unwrap(), "b");

    MAP.get_mut(&1).unwrap().push('!');
    assert_eq!(*MAP.get(&1).unwrap(), "b!");

    assert_eq!(MAP.remove(&1), Some((1, "b!".into())));
    assert!(MAP.get(&1).is_none());
    assert_eq!(MAP.len(), 0);
}

#[test]
fn map_entry_is_atomic_across_threads() {
    static MAP: SharedMap<u32, u64> = SharedMap::new();

    let handles: Vec<_> = (0..8)
        .map(|_| {
            thread::spawn(|| {
                for i in 0..1000 {
                    *MAP.entry(i % 10).or_insert(0) += 1;
                }
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap());

    assert_eq!(MAP.len(), 10);
    assert!(MAP.iter().all(|e| *e.value() == 8 * 100));
}

#[test]
fn map_concurrent_inserts_and_removes() {
    static MAP: SharedMap<u32, u32> = SharedMap::new();

    let handles: Vec<_> = (0..8u32)
        .map(|t| {
            thread::spawn(move || {
                for i in 0..1000 {
                    MAP.insert(t * 1000 + i, i);
                }
                for i in (0..1000).step_by(2) {
                    MAP.remove(&(t * 1000 + i));
                }
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap());

    assert_eq!(MAP.len(), 8 * 500);
}

#[test]
fn default_map_and_set_are_empty() {
    let map = SharedMap::<u8, u8>::default();
    let set = SharedSet::<u8>::default();
    assert!(map.is_empty() && set.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn map_with_user_chosen_lock() {
    static MAP: SharedMap<u32, Arc<RwLock<Vec<u32>>>> = SharedMap::new();

    MAP.insert(1, Arc::default());

    let tasks: Vec<_> = (0..32)
        .map(|i| {
            tokio::spawn(async move {
                // the map reference is dropped before `.await`
                let item = MAP.get(&1).map(|v| Arc::clone(v.value())).unwrap();
                item.write().await.push(i);
            })
        })
        .collect();
    for t in tasks {
        t.await.unwrap();
    }

    let item = Arc::clone(MAP.get(&1).unwrap().value());
    assert_eq!(item.read().await.len(), 32);
}

#[test]
fn set_basic_operations() {
    static SET: SharedSet<&'static str> = SharedSet::new();

    assert!(SET.insert("a"));
    assert!(!SET.insert("a"), "duplicate is rejected");
    assert!(SET.contains("a"));
    assert_eq!(SET.len(), 1);

    assert_eq!(SET.remove("a"), Some("a"));
    assert!(!SET.contains("a"));
    assert!(SET.is_empty());
}

#[test]
fn set_concurrent_inserts_deduplicate() {
    static SET: SharedSet<u32> = SharedSet::new();

    let wins: usize = (0..8)
        .map(|_| {
            thread::spawn(|| (0..1000u32).filter(|i| SET.insert(*i)).count())
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .sum();

    // every value is inserted by exactly one thread
    assert_eq!(wins, 1000);
    assert_eq!(SET.len(), 1000);
}
