use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub fn parallel_map<R: Send>(
    count: usize,
    workers: usize,
    min_parallel: usize,
    weight: impl Fn(usize) -> usize,
    work: impl Fn(usize) -> R + Sync,
) -> Vec<R> {
    if count < min_parallel || workers <= 1 {
        return (0..count).map(work).collect();
    }
    const LARGE_BYTES: usize = 512 * 1024;
    let mut large = Vec::new();
    let mut small = Vec::new();
    for idx in 0..count {
        let len = weight(idx);
        if len >= LARGE_BYTES {
            large.push((idx, len));
        } else {
            small.push(idx);
        }
    }
    large.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<R>>> = (0..count).map(|_| Mutex::new(None)).collect();
    let run_small = || loop {
        let pos = next.fetch_add(1, Ordering::Relaxed);
        if pos >= small.len() {
            break;
        }
        let idx = small[pos];
        *slots[idx].lock().unwrap() = Some(work(idx));
    };
    std::thread::scope(|scope| {
        for _ in 0..(workers - 1).min(small.len()) {
            scope.spawn(&run_small);
        }
        for &(idx, _) in &large {
            *slots[idx].lock().unwrap() = Some(work(idx));
        }
        run_small();
    });
    slots
        .into_iter()
        .map(|slot| slot.into_inner().unwrap().unwrap())
        .collect()
}
