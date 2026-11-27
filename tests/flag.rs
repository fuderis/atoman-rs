use atoman::Flag;
use std::thread;

#[test]
fn basic_operations() {
    let flag = Flag::default();
    assert!(flag.is_disabled());

    assert!(!flag.enable(), "enable returns the previous value");
    assert!(flag.enable());
    assert!(flag.is_enabled());

    assert!(flag.disable());
    assert!(!flag.disable());

    flag.set(true);
    assert!(*flag);
    assert!(flag.toggle(), "toggle returns the previous value");
    assert!(flag.is_disabled());
}

#[test]
fn comparisons_and_conversions() {
    let flag = Flag::from(true);
    assert_eq!(flag, true);
    assert_eq!(true, flag);
    assert_eq!(flag, Flag::new(true));
    assert!(flag > false);
    assert_eq!(flag.to_string(), "true");
    assert!(bool::from(&flag));
}

#[test]
fn guard_disables_on_drop() {
    let flag = Flag::new(false);
    {
        let _guard = flag.guard();
        assert!(flag.is_enabled());
    }
    assert!(flag.is_disabled());
}

#[test]
fn only_one_thread_wins_enable() {
    static FLAG: Flag = Flag::new(false);

    let winners: usize = (0..16)
        .map(|_| thread::spawn(|| !FLAG.enable()))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap() as usize)
        .sum();

    assert_eq!(winners, 1);
    assert!(FLAG.is_enabled());
}

#[test]
fn concurrent_toggles_are_not_lost() {
    static FLAG: Flag = Flag::new(false);

    let handles: Vec<_> = (0..4)
        .map(|_| {
            thread::spawn(|| {
                for _ in 0..1001 {
                    FLAG.toggle();
                }
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap());

    // 4 * 1001 toggles is even: the flag must be back to `false`.
    assert!(FLAG.is_disabled());
}
