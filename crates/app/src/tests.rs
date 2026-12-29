//! The whole program without its window, on folders made for this.
use crate::app::{Act, Button, Field, Shown};
use crate::shot::Stage;
use crate::sizes;
use brisk_core::select::Mods;
use brisk_core::sort::By;
use brisk_platform::ops::Job;
use brisk_platform::transfer::{Held, Way};
use std::path::{Path, PathBuf};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let p = std::env::temp_dir().join(format!("brisk-app-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("Photos/2024")).unwrap();
        std::fs::create_dir_all(p.join("Work")).unwrap();
        for (f, s) in [
            ("a1.txt", "one"),
            ("a2.txt", "two two"),
            ("a10.txt", "ten ten ten"),
            ("Zebra.md", "# z"),
            ("Photos/2024/deep note.txt", "x"),
            ("Work/plan.txt", "p"),
        ] {
            std::fs::write(p.join(f), s).unwrap();
        }
        // The names of folders in %TEMP% can be short ones.
        Dir(PathBuf::from(p.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\")))
    }
    fn s(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
    fn has(&self, f: &str) -> bool {
        self.0.join(f).exists()
    }
    fn stage(&self) -> Stage {
        Stage::new(&self.s(), true, 1.0, 1180.0, 760.0)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn names(s: &Stage) -> Vec<String> {
    let t = s.app.tab();
    t.view.iter().map(|i| t.entry(*i).name.to_string()).collect()
}
fn chosen(s: &Stage) -> Vec<String> {
    s.app.tab().chosen().iter().map(|p| Path::new(p).file_name().unwrap().to_string_lossy().into_owned()).collect()
}

#[test]
fn listing_and_sorting() {
    let d = Dir::new("list");
    let mut s = d.stage();
    assert_eq!(names(&s), ["Photos", "Work", "a1.txt", "a2.txt", "a10.txt", "Zebra.md"]);
    s.app.act(Act::Sort(By::Size));
    assert_eq!(names(&s)[..3], ["Photos", "Work", "a10.txt"]);
    s.app.act(Act::Sort(By::Name));
    s.app.act(Act::Sort(By::Name));
    assert_eq!(names(&s)[2..], ["Zebra.md", "a10.txt", "a2.txt", "a1.txt"]);
}

#[test]
fn walking_about() {
    let d = Dir::new("walk");
    let mut s = d.stage();
    let (x, y) = s.find("Photos").unwrap();
    s.click(x, y, Button::Left, true);
    assert_eq!(names(&s), ["2024"]);
    s.key(VK_DOWN, false, false);
    s.key(VK_RETURN, false, false);
    assert_eq!(names(&s), ["deep note.txt"]);
    // Up selects where one was.
    s.app.key(VK_UP, Mods::default(), true);
    s.settle();
    assert_eq!((names(&s), chosen(&s)), (vec!["2024".to_string()], vec!["2024".to_string()]));
    s.app.act(Act::Back);
    s.app.act(Act::Back);
    s.app.act(Act::Back);
    s.settle();
    assert_eq!((s.app.tab().dir.clone(), chosen(&s)), (d.s(), vec!["Photos".to_string()]));
    s.app.act(Act::Forward);
    s.settle();
    assert_eq!(names(&s), ["2024"]);
}

#[test]
fn an_address() {
    let d = Dir::new("address");
    let mut s = d.stage();
    s.key(VK_L, true, false);
    s.type_in(&format!("{}\\Photos\\2024", d.s()));
    s.key(VK_RETURN, false, false);
    assert_eq!(names(&s), ["deep note.txt"]);
    s.key(VK_L, true, false);
    s.type_in(r"..\nothing");
    s.key(VK_RETURN, false, false);
    assert!(s.app.tab().fault.is_some() && s.app.tab().view.is_empty());
    s.app.act(Act::Back);
    s.settle();
    assert_eq!(names(&s), ["deep note.txt"]);
    // A file is shown in its folder.
    s.app.go(&format!("{}\\a2.txt", d.s()));
    s.settle();
    assert_eq!((s.app.tab().dir.clone(), chosen(&s)), (d.s(), vec!["a2.txt".to_string()]));
}

#[test]
fn typing_filters_and_searches() {
    let d = Dir::new("filter");
    let mut s = d.stage();
    s.type_in("a1");
    assert_eq!((names(&s), chosen(&s)), (vec!["a1.txt".into(), "a10.txt".into()], vec!["a1.txt".to_string()]));
    s.key(VK_BACK, false, false);
    assert_eq!(names(&s), ["a1.txt", "a2.txt", "a10.txt", "Zebra.md"]);
    s.key(VK_ESCAPE, false, false);
    assert_eq!(names(&s).len(), 6);
    s.type_in("deep n");
    assert_eq!(s.app.tab().filter.text(), "deep n");
    assert!(names(&s).is_empty());
    s.key(VK_RETURN, false, false);
    assert_eq!(names(&s), ["deep note.txt"]);
    let i = s.app.tab().view[0];
    assert_eq!(s.app.tab().path_of(i), format!("{}\\Photos\\2024\\deep note.txt", d.s()));
    s.key(VK_ESCAPE, false, false);
    assert_eq!(names(&s).len(), 6);
}

#[test]
fn selecting() {
    let d = Dir::new("select");
    let mut s = d.stage();
    let ((x, y0), (_, y1)) = (s.find("a1.txt").unwrap(), s.find("a10.txt").unwrap());
    s.click(x, y0, Button::Left, false);
    s.app.down(x, y1, Button::Left, Mods { shift: true, ctrl: false }, false);
    s.app.up(x, y1);
    assert_eq!(chosen(&s), ["a1.txt", "a2.txt", "a10.txt"]);
    // Pressing on one of several keeps them, so that they can be dragged. Letting go selects it alone.
    s.app.down(x, y0, Button::Left, Mods::default(), false);
    assert_eq!(chosen(&s).len(), 3);
    s.app.up(x, y0);
    assert_eq!(chosen(&s), ["a1.txt"]);
    // A frame from the empty space.
    let l = s.app.lay.list;
    s.app.down(l.x + 500.0, y1 + 100.0, Button::Left, Mods::default(), false);
    s.app.moved(l.x + 400.0, y1 - 35.0, Mods::default());
    s.app.up(l.x + 400.0, y1 - 35.0);
    assert_eq!(chosen(&s), ["a2.txt", "a10.txt", "Zebra.md"]);
    s.key(VK_A, true, false);
    assert_eq!(chosen(&s).len(), 6);
    s.key(VK_ESCAPE, false, false);
    assert!(chosen(&s).is_empty());
}

#[test]
fn renaming_and_undoing() {
    let d = Dir::new("rename");
    let mut s = d.stage();
    let (x, y) = s.find("a2.txt").unwrap();
    s.click(x, y, Button::Left, false);
    s.key(VK_F2, false, false);
    // Only the name is selected, not what kind of file it is.
    s.type_in("second one");
    s.key(VK_RETURN, false, false);
    assert!(s.until(|a| !a.undo.is_empty()));
    assert!(d.has("second one.txt") && !d.has("a2.txt"));
    assert_eq!(chosen(&s), ["second one.txt"]);
    s.key(VK_Z, true, false);
    assert!(s.until(|a| a.toast.as_ref().is_some_and(|t| t.text.contains("taken back"))));
    assert!(d.has("a2.txt") && !d.has("second one.txt"));
    // What cannot be a name is refused before anything is touched.
    let (x, y) = s.find("a2.txt").unwrap();
    s.click(x, y, Button::Left, false);
    s.key(VK_F2, false, false);
    s.type_in("what?");
    s.key(VK_RETURN, false, false);
    assert!(s.app.toast.as_ref().unwrap().bad && d.has("a2.txt"));
}

#[test]
fn a_new_folder_wants_a_name() {
    let d = Dir::new("new");
    let mut s = d.stage();
    s.key(VK_N, true, true);
    assert!(s.until(|a| a.rename.is_some()));
    s.type_in("Taxes");
    s.key(VK_RETURN, false, false);
    assert!(s.until(|a| a.undo.len() == 2));
    assert!(d.has("Taxes") && !d.has("New folder"));
    assert_eq!(chosen(&s), ["Taxes"]);
}

#[test]
fn deleting_and_undoing() {
    let d = Dir::new("delete");
    let mut s = d.stage();
    let (x, y) = s.find("a1.txt").unwrap();
    s.click(x, y, Button::Left, false);
    s.key(VK_DELETE, false, false);
    assert!(s.until(|a| !a.undo.is_empty()));
    assert!(!d.has("a1.txt") && !names(&s).contains(&"a1.txt".into()));
    s.app.act(Act::Undo);
    assert!(s.until(|a| a.toast.as_ref().is_some_and(|t| t.text.contains("taken back"))));
    assert_eq!(std::fs::read_to_string(d.0.join("a1.txt")).unwrap(), "one");
    assert!(names(&s).contains(&"a1.txt".into()));
}

#[test]
fn dropping_files() {
    let d = Dir::new("drop");
    let mut s = d.stage();
    let files = vec![format!("{}\\a1.txt", d.s()), format!("{}\\a2.txt", d.s())];
    let (x, y) = s.find("Work").unwrap();
    let (x, y) = (x as i32, y as i32);
    // Into the folder they are in already: nothing to do.
    let l = s.app.lay.list;
    assert_eq!(s.app.held(Held::Over { x: x + 300, y: (l.bottom() - 9.0) as i32, ctrl: false, shift: false }, &files), Way::No);
    assert_eq!(s.app.held(Held::Over { x, y, ctrl: false, shift: false }, &files), Way::Move);
    assert!(s.app.target.is_some());
    assert_eq!(s.app.held(Held::Dropped { x, y, ctrl: false, shift: false }, &files), Way::Move);
    assert!(s.until(|a| !a.undo.is_empty()));
    assert!(d.has("Work/a1.txt") && d.has("Work/a2.txt") && !d.has("a1.txt"));
    s.app.act(Act::Undo);
    assert!(s.until(|a| a.toast.as_ref().is_some_and(|t| t.text.contains("taken back"))));
    assert!(d.has("a1.txt") && d.has("a2.txt") && !d.has("Work/a1.txt"));
}

#[test]
fn changes_from_outside() {
    let d = Dir::new("outside");
    let mut s = d.stage();
    let (x, y) = s.find("a2.txt").unwrap();
    s.click(x, y, Button::Left, false);
    std::fs::write(d.0.join("a0.txt"), "new").unwrap();
    assert!(s.until(|a| a.tab().entries.iter().any(|e| &*e.name == "a0.txt")));
    // The selection stays with the file, though it is further down now.
    assert_eq!(chosen(&s), ["a2.txt"]);
}

#[test]
fn looking_into_a_file() {
    let d = Dir::new("preview");
    let mut s = d.stage();
    let (x, y) = s.find("a10.txt").unwrap();
    s.click(x, y, Button::Left, false);
    s.key(VK_SPACE, false, false);
    assert!(s.until(|a| a.preview.as_ref().is_some_and(|p| p.shown.is_some())));
    assert!(matches!(&s.app.preview.as_ref().unwrap().shown, Some(Shown::Text(t)) if t[0] == "ten ten ten"));
    s.key(VK_DOWN, false, false);
    assert_eq!(s.app.preview.as_ref().unwrap().name, "Zebra.md");
    s.key(VK_ESCAPE, false, false);
    assert!(s.app.preview.is_none());
}

#[test]
fn tabs() {
    let d = Dir::new("tabs");
    let mut s = d.stage();
    let (x, y) = s.find("Work").unwrap();
    s.click(x, y, Button::Middle, false);
    assert_eq!((s.app.tabs.len(), s.app.on, names(&s)), (2, 1, vec!["plan.txt".to_string()]));
    // Something happens to the folder of the tab behind.
    std::fs::write(d.0.join("later.txt"), "").unwrap();
    assert!(s.until(|a| a.tabs[0].stale));
    s.key(VK_TAB, true, false);
    assert_eq!(s.app.on, 0);
    assert!(names(&s).contains(&"later.txt".into()));
    s.key(VK_W, true, false);
    assert_eq!((s.app.tabs.len(), names(&s)), (1, vec!["plan.txt".to_string()]));
    s.key(VK_W, true, false);
    assert_eq!(s.app.asks.pop_front(), Some(crate::app::Ask::Close));
}

#[test]
fn the_menu() {
    let d = Dir::new("menu");
    let mut s = d.stage();
    let (x, y) = s.find("a1.txt").unwrap();
    s.click(x, y, Button::Right, false);
    let m = s.app.menu.as_ref().unwrap();
    assert!(m.items.iter().any(|i| i.act == Act::Rename));
    let r = s.app.spots.iter().find(|s| s.act == Act::Rename).unwrap().r;
    s.click(r.cx(), r.cy(), Button::Left, false);
    assert!(s.app.menu.is_none() && s.app.rename.is_some());
    s.key(VK_ESCAPE, false, false);
    // A click beside it closes it and does nothing else.
    s.click(x, y, Button::Right, false);
    let was = chosen(&s);
    s.click(4.0, 700.0, Button::Left, false);
    assert!(s.app.menu.is_none());
    assert_eq!(chosen(&s), was);
}

#[test]
fn another_card_takes_over() {
    use brisk_draw::{rect, Card, Color, Gfx};
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::*;
    // Never shown.
    let h = unsafe { CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 200, 100, None, None, None, None) }.unwrap();
    let mut gfx = Gfx::new(true).unwrap();
    let mut screen = gfx.screen(h.0 as isize, 200, 100).unwrap();
    for _ in 0..3 {
        screen.paint(1.0, false, |p| p.fill(rect(0.0, 0.0, 50.0, 50.0), 4.0, Color::WHITE)).unwrap();
        gfx = Gfx::with(Card::new(true).unwrap(), Some(&gfx)).unwrap();
        screen.renew(&gfx).unwrap();
        screen.resize(220, 90).unwrap();
    }
    screen.paint(1.0, false, |_| {}).unwrap();
    unsafe { DestroyWindow(h) }.unwrap();
}
#[test]
fn not_gone_before_the_files_are() {
    let d = Dir::new("leave");
    let mut s = d.stage();
    assert!(!s.app.leave_when_done());
    s.app.act(Act::NewFolder);
    assert!(s.app.leave_when_done());
    assert!(s.until(|a| a.asks.contains(&crate::app::Ask::Close)));
    assert!(d.has("New folder") && !s.app.leave_when_done());
}

#[test]
fn the_menu_key() {
    let d = Dir::new("menukey");
    let mut s = d.stage();
    s.key(VK_DOWN, false, false);
    s.key(VK_DOWN, false, false);
    s.key(VK_APPS, false, false);
    s.key(VK_DOWN, false, false);
    s.key(VK_RETURN, false, false);
    // The first entry is to open what was selected.
    assert_eq!(names(&s), ["plan.txt"]);
}

fn index(s: &Stage, name: &str) -> u32 {
    s.app.tab().entries.iter().position(|e| &*e.name == name).unwrap() as u32
}
fn holds(s: &Stage, name: &str) -> Option<u64> {
    match s.app.size_of(index(s, name)) {
        sizes::Shown::Known(w) if !w.part => Some(w.bytes),
        _ => None,
    }
}
/// Where something that can be clicked was painted.
fn spot(s: &Stage, what: impl Fn(&Act) -> bool) -> Option<(f32, f32)> {
    s.app.spots.iter().rev().find(|s| what(&s.act)).map(|s| s.r.center_point())
}
fn press(s: &mut Stage, what: impl Fn(&Act) -> bool) {
    let (x, y) = spot(s, what).expect("it is on the screen");
    s.app.moved(x, y, Mods::default());
    s.click(x, y, Button::Left, false);
}

#[test]
fn what_folders_hold() {
    let d = Dir::new("sizes");
    std::fs::write(d.0.join("Work/large.bin"), vec![0; 5000]).unwrap();
    let mut s = d.stage();
    if !s.app.tab().quick {
        // A disk with an arm: nothing is counted unasked, but a button appears under the pointer.
        assert_eq!(holds(&s, "Work"), None);
        for n in ["Work", "Photos"] {
            let (x, y) = s.find(n).unwrap();
            s.app.moved(x, y, Mods::default());
            s.settle();
            press(&mut s, |a| matches!(a, Act::Weigh(_)));
        }
    }
    assert_eq!((holds(&s, "Photos"), holds(&s, "Work")), (Some(1), Some(5001)));
    s.app.act(Act::Sort(By::Size));
    assert_eq!(names(&s)[..2], ["Work", "Photos"]);
    s.app.act(Act::Sort(By::Name));
    // We move something ourselves: what was counted is forgotten, here and above.
    s.app.job(Job::Move { from: vec![format!("{}\\Work\\large.bin", d.s())], to: format!("{}\\Photos\\2024", d.s()) }, String::new(), false);
    assert!(s.until(|a| !a.undo.is_empty()));
    if s.app.tab().quick {
        assert_eq!((holds(&s, "Photos"), holds(&s, "Work")), (Some(5001), Some(1)));
        // Deep down somebody else writes. F5 sees it.
        std::fs::write(d.0.join("Photos/2024/more"), "12345").unwrap();
        s.key(VK_F5, false, false);
        assert_eq!(holds(&s, "Photos"), Some(5006));
    } else {
        assert_eq!((holds(&s, "Photos"), holds(&s, "Work")), (None, None));
    }
}

#[test]
fn counting_on_request() {
    let d = Dir::new("ask");
    let mut s = d.stage();
    // As if on a slow disk.
    s.app.tabs[0].quick = false;
    s.app.sizes.clear();
    s.app.dirty = true;
    s.settle();
    assert_eq!(s.app.size_of(index(&s, "Work")), sizes::Shown::Ask);
    let (x, y) = s.find("Work").unwrap();
    s.app.moved(x, y, Mods::default());
    s.settle();
    press(&mut s, |a| matches!(a, Act::Weigh(_)));
    assert_eq!((holds(&s, "Work"), s.app.size_of(index(&s, "Photos"))), (Some(1), sizes::Shown::Ask));
    // The button does not take the row away from the pointer for good.
    s.click(x, y, Button::Left, false);
    assert_eq!(chosen(&s), ["Work"]);
    // All others from the menu.
    s.click(x, y + 400.0, Button::Right, false);
    press(&mut s, |a| matches!(a, Act::Weigh(_)));
    assert_eq!(holds(&s, "Photos"), Some(1));
}

#[test]
fn many_new_names() {
    let d = Dir::new("batch");
    let mut s = d.stage();
    let pick = |s: &mut Stage| {
        let ((x, y0), (_, y1)) = (s.find("a1.txt").unwrap(), s.find("a10.txt").unwrap());
        s.click(x, y0, Button::Left, false);
        s.app.down(x, y1, Button::Left, Mods { shift: true, ctrl: false }, false);
        s.app.up(x, y1);
        s.key(VK_F2, false, false);
    };
    pick(&mut s);
    let b = s.app.batch.as_ref().unwrap();
    assert_eq!((b.old.len(), b.ready()), (3, false));
    // Nothing gets through to the list behind.
    s.key(VK_DELETE, false, false);
    s.key(VK_A, true, false);
    assert!(d.has("a1.txt") && s.app.typing == Some(Field::Find));
    s.key(VK_TAB, false, false);
    s.type_in("Trip to Rome ##");
    let b = s.app.batch.as_ref().unwrap();
    assert_eq!(b.new.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Trip to Rome 01.txt", "Trip to Rome 02.txt", "Trip to Rome 03.txt"]);
    s.key(VK_RETURN, false, false);
    assert!(s.until(|a| !a.undo.is_empty()));
    assert!(d.has("Trip to Rome 02.txt") && !d.has("a2.txt"));
    assert_eq!(chosen(&s).len(), 3);
    s.key(VK_Z, true, false);
    assert!(s.until(|a| a.toast.as_ref().is_some_and(|t| t.text.contains("taken back"))));
    assert_eq!(["a1.txt", "a2.txt", "a10.txt"].map(|f| std::fs::read_to_string(d.0.join(f)).unwrap()), ["one", "two two", "ten ten ten"]);
    // Somebody has that name already: it cannot be begun, neither with a key nor with the button.
    std::fs::write(d.0.join("b1.txt"), "mine").unwrap();
    assert!(s.until(|a| a.tab().entries.iter().any(|e| &*e.name == "b1.txt")));
    pick(&mut s);
    s.type_in("A");
    s.key(VK_TAB, false, false);
    s.type_in("b");
    assert_eq!(s.app.batch.as_ref().unwrap().wrong(), 1);
    s.key(VK_RETURN, false, false);
    assert!(s.app.batch.is_some() && spot(&s, |a| *a == Act::Batch(true)).is_none());
    s.key(VK_ESCAPE, false, false);
    assert!(s.app.batch.is_none() && s.app.typing.is_none() && d.has("a1.txt"));
}

#[test]
fn unfolding_folders() {
    let d = Dir::new("tree");
    let mut s = d.stage();
    s.app.act(Act::Pin(d.s()));
    s.settle();
    let below = |s: &Stage, n: &str| {
        let p = format!("{}\\{n}", d.s());
        spot(s, move |a| *a == Act::Go(p.clone()))
    };
    // The arrows are there while the pointer is.
    let root = d.s();
    assert!(spot(&s, |a| matches!(a, Act::Fold(..))).is_none() && below(&s, "Work").is_none());
    s.app.moved(100.0, 400.0, Mods::default());
    s.settle();
    press(&mut s, |a| matches!(a, Act::Fold(r, p) if *r == root && *p == root));
    let photos = format!("{}\\Photos", d.s());
    press(&mut s, |a| matches!(a, Act::Fold(_, p) if *p == photos));
    assert!(below(&s, r"Photos\2024").is_some() && below(&s, "Work").is_some() && below(&s, "a1.txt").is_none());
    press(&mut s, |a| *a == Act::Go(photos.clone()));
    assert_eq!(names(&s), ["2024"]);
    // What we change shows, though nobody looks at that folder.
    s.app.job(Job::Folder { dir: format!("{}\\Work", d.s()), name: "New".into() }, String::new(), false);
    assert!(s.until(|a| !a.undo.is_empty()));
    let work = format!("{}\\Work", d.s());
    press(&mut s, |a| matches!(a, Act::Fold(_, p) if *p == work));
    assert!(below(&s, r"Work\New").is_some());
    s.app.act(Act::Undo);
    assert!(s.until(|a| a.toast.as_ref().is_some_and(|t| t.text.contains("taken back"))));
    assert!(below(&s, r"Work\New").is_none());
    press(&mut s, |a| matches!(a, Act::Fold(r, p) if *r == root && *p == root));
    assert!(below(&s, "Work").is_none());
}

#[test]
fn a_side_bar_longer_than_the_window() {
    let d = Dir::new("side");
    for i in 0..60 {
        std::fs::create_dir(d.0.join(format!("folder {i:02}"))).unwrap();
    }
    let mut s = d.stage();
    s.app.act(Act::Pin(d.s()));
    s.app.fold(&d.s(), &d.s());
    s.settle();
    assert!(s.app.side_reach > 500.0);
    let last = Act::Go(format!("{}\\folder 59", d.s()));
    assert!(spot(&s, |a| *a == last).is_none());
    s.app.moved(100.0, 400.0, Mods::default());
    for _ in 0..40 {
        s.app.wheel(-1.0);
    }
    s.settle();
    assert_eq!(s.app.side_scroll.target(), s.app.side_reach);
    assert_eq!(s.app.tab().scroll.target(), 0.0);
    // No part of the side bar can be clicked where the tools are.
    let top = s.app.frame.side.y;
    assert!(s.app.spots.iter().filter(|s| matches!(s.act, Act::Fold(..))).all(|s| s.r.y >= top));
    // Pulling at its edge.
    let e = s.app.frame.edge;
    s.app.down(e.cx(), 300.0, Button::Left, Mods::default(), false);
    s.app.moved(330.0, 300.0, Mods::default());
    s.app.up(330.0, 300.0);
    s.settle();
    assert_eq!((s.app.cfg.side, s.app.frame.side.w), (Some(330), 330.0));
}

#[test]
fn two_folders_side_by_side() {
    let d = Dir::new("panes");
    let mut s = d.stage();
    let far = |s: &Stage| {
        let t = &s.app.tabs[s.app.other().unwrap()];
        t.view.iter().map(|i| t.entry(*i).name.to_string()).collect::<Vec<_>>()
    };
    s.key(VK_3, true, false);
    assert_eq!((s.app.tabs.len(), s.app.on, s.app.other()), (2, 0, Some(1)));
    assert!(s.app.lay.list.right() < s.app.far.list.x);
    assert_eq!(far(&s), names(&s));
    s.app.go(&format!("{}\\Work", d.s()));
    s.settle();
    assert_eq!((names(&s), far(&s).len()), (vec!["plan.txt".to_string()], 6));
    // Over there, from here.
    s.key(VK_DOWN, false, false);
    s.key(VK_F5, true, false);
    assert!(s.until(|a| !a.undo.is_empty()));
    assert!(d.has("plan.txt") && d.has("Work/plan.txt") && far(&s).contains(&"plan.txt".into()));
    // What has arrived is selected there. The other half answers to a click.
    let l = s.app.far.list;
    s.key(VK_TAB, false, false);
    assert_eq!((s.app.on, s.app.right, chosen(&s)), (1, true, vec!["plan.txt".to_string()]));
    assert_eq!(s.app.lay.list, l);
    let left = s.app.far.list;
    s.click(left.x + 60.0, left.y + 15.0, Button::Left, false);
    assert_eq!((s.app.on, s.app.right, chosen(&s)), (0, false, vec!["plan.txt".to_string()]));
    // Dropping something there, on a folder.
    let k = far(&s).iter().position(|n| n == "Photos").unwrap() as i32;
    let (x, y) = (l.x as i32 + 60, l.y as i32 + 15 + 30 * k);
    let files = vec![format!("{}\\Work\\plan.txt", d.s())];
    assert_eq!(s.app.held(Held::Over { x, y, ctrl: false, shift: false }, &files), Way::Move);
    assert_eq!(s.app.target.as_ref().unwrap().path, format!("{}\\Photos", d.s()));
    assert_eq!(s.app.held(Held::Dropped { x, y, ctrl: false, shift: false }, &files), Way::Move);
    assert!(s.until(|a| a.undo.len() == 2));
    assert!(d.has("Photos/plan.txt") && !d.has("Work/plan.txt") && names(&s).is_empty());
    // Something changes outside: both see it.
    std::fs::write(d.0.join("later.txt"), "").unwrap();
    assert!(s.until(|a| a.tabs[1].entries.iter().any(|e| &*e.name == "later.txt")));
    // The tab of the other half is where the keyboard goes, not a second copy of it.
    press(&mut s, |a| *a == Act::Tab(1));
    assert_eq!((s.app.on, s.app.other()), (1, Some(0)));
    // One again: what was only opened for this is closed, whichever half is in use.
    s.key(VK_TAB, false, false);
    s.key(VK_3, true, false);
    assert_eq!((s.app.tabs.len(), s.app.other(), s.app.tab().path.clone()), (1, None, format!("{}\\Work", d.s())));
    assert!(s.app.lay.list.w > 800.0);
}

#[test]
fn halves_and_tabs() {
    let d = Dir::new("halves");
    let mut s = d.stage();
    s.app.open_tab(&format!("{}\\Work", d.s()));
    s.settle();
    s.key(VK_3, true, false);
    let ids: Vec<u64> = s.app.tabs.iter().map(|t| t.id).collect();
    assert_eq!((s.app.on, s.app.other()), (1, Some(2)));
    // Closing the tab in use leaves the other half.
    s.key(VK_W, true, false);
    assert_eq!((s.app.other(), s.app.tab().id, s.app.right), (None, ids[2], false));
    // Another tab comes into this half; the other stays.
    s.key(VK_3, true, false);
    let o = s.app.other().map(|o| s.app.tabs[o].id);
    s.app.act(Act::Tab(0));
    s.settle();
    assert_eq!((s.app.tab().id, s.app.other().map(|o| s.app.tabs[o].id)), (ids[0], o));
    // A tab before both goes: they keep their places.
    s.app.act(Act::Tab(1));
    s.app.act(Act::CloseTab(0));
    assert_eq!((s.app.tab().id, s.app.other().map(|o| s.app.tabs[o].id)), (ids[2], o));
    // A name being typed is taken before the other half has the keyboard, and only there.
    s.app.act(Act::Up);
    s.settle();
    let (x, y) = s.find("a1.txt").unwrap();
    s.click(x, y, Button::Left, false);
    s.key(VK_F2, false, false);
    s.type_in("first");
    let l = s.app.far.list;
    s.click(l.x + 60.0, l.bottom() - 20.0, Button::Left, false);
    assert!(s.until(|a| !a.undo.is_empty()));
    assert!(d.has("first.txt") && !d.has("a1.txt") && s.app.right);
    // Too narrow for two: only the one in use, and nothing of the other can be clicked.
    s.w = 480.0;
    s.app.dirty = true;
    s.settle();
    assert_eq!((s.app.far.list.w, s.app.other().is_some()), (0.0, true));
}

#[test]
fn nothing_jumps() {
    let d = Dir::new("jump");
    for i in 0..100 {
        std::fs::write(d.0.join(format!("b{i}")), "").unwrap();
    }
    let mut s = d.stage();
    s.key(VK_DOWN, false, false);
    s.app.moved(700.0, 400.0, Mods::default());
    s.app.wheel(-10.0);
    s.settle();
    let at = s.app.tab().scroll.target();
    assert!(at > 500.0);
    std::fs::write(d.0.join("zz"), "").unwrap();
    assert!(s.until(|a| a.tab().entries.iter().any(|e| &*e.name == "zz")));
    assert_eq!(s.app.tab().scroll.target(), at);
}

#[test]
fn how_it_is_set() {
    let d = Dir::new("options");
    let mut s = d.stage();
    press(&mut s, |a| *a == Act::Options);
    let m = s.app.menu.as_ref().unwrap();
    assert!(m.items.iter().any(|i| i.act == Act::Tiles(false) && i.lit) && m.items.iter().any(|i| matches!(i.act, Act::Usual(_))));
    press(&mut s, |a| *a == Act::Split);
    assert!(s.app.menu.is_none() && s.app.cfg.split && s.app.other().is_some());
    // In a window as small as it gets, everything is still inside.
    (s.w, s.h) = (460.0, 200.0);
    s.app.act(Act::Options);
    s.settle();
    assert!(s.app.spots.iter().rev().take_while(|s| s.act != Act::Nothing).all(|s| s.r.bottom() <= 200.0 && s.r.right() <= 460.0));
}

#[test]
fn files_in_the_cloud_stay_there() {
    let d = Dir::new("cloud");
    // What a program for the cloud does to a file whose content it has taken away.
    let ok = std::process::Command::new("attrib").args(["+O", &d.0.join("a2.txt").to_string_lossy()]).status().unwrap().success();
    assert!(ok);
    let mut s = d.stage();
    let away: Vec<_> = s.app.tab().entries.iter().filter(|e| e.away()).map(|e| e.name.to_string()).collect();
    assert_eq!(away, ["a2.txt"]);
    let mut look = |name: &str| {
        let (x, y) = s.find(name).unwrap();
        s.click(x, y, Button::Left, false);
        s.key(VK_SPACE, false, false);
        let shown = s.app.preview.take().unwrap().shown.unwrap();
        s.settle();
        shown
    };
    assert!(matches!(look("a2.txt"), Shown::Away));
    assert!(matches!(look("a1.txt"), Shown::Text(_)));
}

#[test]
fn a_server_is_a_folder_like_any_other() {
    let mut s = Stage::new(r"\\localhost", true, 1.0, 1180.0, 760.0);
    s.app.act(Act::Hidden);
    s.settle();
    // Not every computer shares its disks.
    let Some((x, y)) = s.find("C$") else { return };
    // Nothing can be made or changed here, so nothing of the kind is offered.
    let no = |a: &Act| matches!(a, Act::NewFolder | Act::NewFile | Act::Paste | Act::Cut | Act::Rename | Act::Bin | Act::Terminal);
    let (l, before) = (s.app.lay.list, names(&s));
    for (x, y) in [(x, y), (l.cx(), l.bottom() - 4.0)] {
        s.click(x, y, Button::Right, false);
        let m = s.app.menu.take().unwrap();
        assert!(!m.items.iter().any(|i| no(&i.act)));
        assert!(!m.items[0].is_line() && !m.items.last().unwrap().is_line() && !m.items.windows(2).any(|w| w[0].is_line() && w[1].is_line()));
    }
    for a in [Act::NewFolder, Act::Paste, Act::Bin, Act::Rename] {
        s.app.toast = None;
        s.app.act(a);
        assert!(s.app.toast.as_ref().is_some_and(|t| t.bad) && s.app.rename.is_none());
    }
    s.settle();
    let over = Held::Over { x: l.cx() as i32, y: l.bottom() as i32 - 4, ctrl: false, shift: false };
    assert_eq!(s.app.held(over, &[r"C:\x.txt".into()]), Way::No);
    assert_eq!(names(&s), before);
    // In and out again, as everywhere.
    s.click(x, y, Button::Left, true);
    assert_eq!(s.app.tab().path, r"\\localhost\C$");
    if s.app.tab().fault.is_none() {
        assert!(names(&s).iter().any(|n| n.eq_ignore_ascii_case("Windows")));
    }
    s.app.act(Act::Up);
    s.settle();
    assert_eq!((s.app.tab().path.as_str(), s.app.tab().chosen()), (r"\\localhost", vec![r"\\localhost\C$".to_string()]));
}
