//! `memory::return_freed` answers on every system this repository builds
//! for; what it saves a resident process is measured where one runs
//! (`hide-holder/tests/it/memory.rs`). `memory::pressure` reads the live
//! level on every CI lane; a system without the signal is an error, which
//! the module's own tests drive with the text and levels it rejects.
//! `memory::total` reads the machine's memory on every CI lane, and
//! `memory::available` reads beside it.

#[test]
fn freed_memory_can_be_given_back() {
    let blocks: Vec<Vec<u8>> = (0..1024)
        .map(|index| vec![index as u8; 16 * 1024])
        .collect();
    drop(blocks);
    hide_platform::memory::return_freed().unwrap();
    // Asked again with nothing freed since, it still answers.
    hide_platform::memory::return_freed().unwrap();
}

/// The level reads on macOS, Linux and Windows, and reading it again
/// answers again: nothing is held open between reads.
#[test]
fn the_machines_memory_pressure_reads_as_a_level() {
    for _ in 0..3 {
        let level =
            hide_platform::memory::pressure().expect("this system reports its memory pressure");
        println!("memory pressure: {level:?}");
    }
}

/// The machine's memory reads on macOS, Linux and Windows as a size no
/// machine that runs Hide is without (at least 1 GiB), the same each read.
#[test]
fn the_machines_memory_reads_as_its_size() {
    let total = hide_platform::memory::total().expect("this system reports its memory");
    println!("memory: {total} bytes");
    assert!(total >= 1024 * 1024 * 1024, "{total} bytes");
    assert_eq!(hide_platform::memory::total().unwrap(), total);
}

/// Available memory reads on macOS, Linux and Windows as more than nothing
/// and no more than the machine has; what it counts is the module's
/// (`memory::available`).
#[test]
fn available_memory_reads_within_the_machines_memory() {
    let total = hide_platform::memory::total().unwrap();
    let available =
        hide_platform::memory::available().expect("this system reports its available memory");
    println!("available: {available} bytes of {total}");
    assert!(
        available > 0 && available <= total,
        "{available} of {total}"
    );
}
