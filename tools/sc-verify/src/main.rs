//! Checks the library against the installed game: one program, one parse.
//!
//! Every check is a function over the shared [`World`], which loads each
//! index when the first check asks for it. Checks run side by side; one that
//! fails does not stop the others.
//!
//! ```bash
//! just verify               # all of them
//! just verify loot          # those whose name contains "loot"
//! just verify --list
//! ```
//!
//! A probe (`crates/*/examples`) is for looking at data. What must stay true
//! about it is a check here: add a function to the crate's module and its
//! line to `CHECKS`. Numbers that a game patch may move belong to the build
//! named in the message, so a failure after a patch asks for a look at the
//! data first.

mod acquisitions;
mod extract;
mod gathering;
mod locations;
mod loot;
mod mining;
mod prospects;
mod refining;
mod surface;
mod vehicles;
mod visuals;
mod world;

use std::cell::RefCell;
use std::error::Error;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use world::World;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// What a check found, in one line.
type Outcome = Result<String, Box<dyn Error>>;
/// Its name (`crate::what`) and the function.
type Check = (&'static str, fn(&World) -> Outcome);

/// How many checks run at once: more than are ever busy, since most wait for
/// a shared index.
const WORKERS: usize = 12;

thread_local! {
    /// The last panic of this thread, with where it happened.
    static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = args.iter().any(|a| a == "--list");
    let filters: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let checks: Vec<Check> = [
        loot::CHECKS,
        locations::CHECKS,
        acquisitions::CHECKS,
        gathering::CHECKS,
        mining::CHECKS,
        prospects::CHECKS,
        refining::CHECKS,
        surface::CHECKS,
        extract::CHECKS,
        vehicles::CHECKS,
        visuals::CHECKS,
    ]
    .concat()
    .into_iter()
    .filter(|(name, _)| filters.is_empty() || filters.iter().any(|f| name.contains(f.as_str())))
    .collect();
    if list {
        for (name, _) in &checks {
            println!("{name}");
        }
        return ExitCode::SUCCESS;
    }
    if checks.is_empty() {
        eprintln!("no check is called {filters:?}; --list names them");
        return ExitCode::FAILURE;
    }
    let start = Instant::now();
    let world = match World::load() {
        Ok(world) => world,
        Err(e) => {
            eprintln!("the game data does not load: {e}");
            return ExitCode::FAILURE;
        }
    };
    std::panic::set_hook(Box::new(|info| {
        PANIC.with(|p| *p.borrow_mut() = info.to_string());
    }));
    let next = AtomicUsize::new(0);
    let failed: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(checks.len()) {
            scope.spawn(|| {
                while let Some((name, check)) = checks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let t = Instant::now();
                    let result = catch_unwind(AssertUnwindSafe(|| check(&world)));
                    let took = t.elapsed().as_secs_f64();
                    let error = match result {
                        Ok(Ok(found)) => {
                            println!("ok    {name} ({took:.1} s): {found}");
                            continue;
                        }
                        Ok(Err(e)) => e.to_string(),
                        Err(_) => PANIC.with(|p| p.borrow().clone()),
                    };
                    println!("FAIL  {name} ({took:.1} s): {error}");
                    failed.lock().expect("no panic holds it").push(name);
                }
            });
        }
    });
    let failed = failed.into_inner().expect("no panic holds it");
    println!(
        "\n{} checks, {} failed, {:.0} s{}",
        checks.len(),
        failed.len(),
        start.elapsed().as_secs_f64(),
        world.timings()
    );
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        println!("failed: {}", failed.join(", "));
        ExitCode::FAILURE
    }
}
