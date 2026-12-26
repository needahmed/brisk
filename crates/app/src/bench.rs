//! How long things take, measured the way they are used.
use crate::shot::Stage;
use brisk_core::filter::Filter;
use brisk_core::sort::Order;
use brisk_platform::dir;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
/// The middle of several runs, and how many there were.
fn middle(n: usize, mut f: impl FnMut() -> f64) -> f64 {
    let mut v: Vec<f64> = (0..n).map(|_| f()).collect();
    v.sort_by(f64::total_cmp);
    v[n / 2]
}

/// `--bench <folder>`, or `--bench <folder> list` for all names below it, or `sizes` for what its folders hold.
pub fn run(args: &[String]) {
    let Some(dir) = args.first() else { return eprintln!("--bench <folder>") };
    let no = AtomicBool::new(false);
    let e = match dir::read(dir, &no) {
        Ok(e) => e,
        Err(e) => return eprintln!("{dir}: {e:?}"),
    };
    if args.get(1).is_some_and(|a| a == "list") {
        return dir::walk(dir, &no, |_, _| true, |v| v.iter().for_each(|e| println!("{}", e.path(dir))));
    }
    let dirs: Vec<String> = e.iter().filter(|e| e.holds()).map(|e| e.path(dir)).collect();
    if args.get(1).is_some_and(|a| a == "sizes") {
        return dir::weigh(&dirs, &no, None, |n, w| match w {
            Some(w) => println!("{}\t{}\t{}", dirs[n], w.bytes, if w.part { "not all" } else { "" }),
            None => println!("{}\tcannot be read", dirs[n]),
        });
    }
    println!("{} entries in {dir}", e.len());
    println!(
        "  read        {:8.2} ms",
        middle(9, || {
            let t = Instant::now();
            let _ = dir::read(dir, &no);
            ms(t)
        })
    );
    println!(
        "  sort        {:8.2} ms",
        middle(9, || {
            let t = Instant::now();
            let _ = crate::jobs::arrange(&e, Order::default(), true);
            ms(t)
        })
    );
    let f = Filter::new("a 1");
    let mut b = String::new();
    println!(
        "  filter      {:8.2} ms",
        middle(9, || {
            let t = Instant::now();
            let n = e.iter().filter(|e| f.matches(&e.name, &mut b)).count();
            std::hint::black_box(n);
            ms(t)
        })
    );
    let t = Instant::now();
    let mut s = Stage::new(dir, true, 1.0, 1180.0, 760.0);
    println!("  first look  {:8.2} ms   (with all icons, and 60 ms of waiting for more)", ms(t));
    println!(
        "  paint       {:8.2} ms   (on the processor)",
        middle(30, || {
            let t = Instant::now();
            s.paint();
            ms(t)
        })
    );
    for (w, h) in [(1180, 760), (1920, 1040), (2560, 1400), (3840, 2100)] {
        for soft in [true, false] {
            if let Ok((mid, slow)) = crate::win::pace(dir, soft, w, h) {
                println!("  scroll {w}x{h} {}  {mid:6.2} ms, 95 of 100 below {slow:.2} ms", if soft { "processor" } else { "card     " });
            }
        }
    }
    let seen = AtomicUsize::new(0);
    let t = Instant::now();
    dir::walk(
        dir,
        &no,
        |_, _| {
            seen.fetch_add(1, Relaxed);
            false
        },
        |_| {},
    );
    let took = ms(t);
    println!("  search all  {took:8.2} ms   ({} files and folders below)", seen.load(Relaxed));
    let t = Instant::now();
    dir::weigh(&dirs, &no, None, |_, _| {});
    println!("  weigh all   {:8.2} ms   ({} folders, {})", ms(t), dirs.len(), if brisk_platform::drives::quick(dir) { "unasked" } else { "on request" });
}
