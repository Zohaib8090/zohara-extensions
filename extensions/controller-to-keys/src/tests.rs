use zohara_extension::controller::{BUTTONS, Connected, Kind, Press, Pull, Side, Tilt};
use zohara_extension::{Control, Look, Scene, Touch};

use crate::app::{App, Do, Page, Tab};
use crate::names::{self, ACTS};
use crate::sets::{Job, MOST_SETS, READY, Set, Sets, Way};

fn info(controller: u32, kind: Kind, buttons: &[&str]) -> Connected {
    let buttons = buttons.iter().map(|b| b.to_string()).collect();
    let sides = vec![Side::Left, Side::Right];
    Connected { controller, name: "Test".into(), kind, buttons, sticks: sides.clone(), triggers: sides }
}

/// One that plays with a controller that has everything.
fn playing(set: &str) -> App {
    let sets = Sets { sets: vec![Set::ready(set).unwrap(), Set::ready("Desktop").unwrap()], ..Sets::default() };
    let mut app = App::new(sets);
    app.screen(1280.0, 720.0);
    assert_eq!(app.may(true, true, true), [Do::Listen(Some(false)), Do::Draw]);
    app.connected(info(1, Kind::Xbox, &BUTTONS[..20]));
    app
}

fn button(app: &mut App, button: &str, down: bool) -> Vec<Do> {
    app.button(&Press { controller: 1, button: button.into() }, down)
}

fn tilt(app: &mut App, stick: Side, x: f64, y: f64) -> Vec<Do> {
    app.tilt(Tilt { controller: 1, stick, x, y })
}

fn tap(app: &mut App, control: &str) -> Vec<Do> {
    assert!(app.controls().iter().any(|c| c.id == control), "there is no {control} on {:?}", app.page);
    app.finger_down(&Touch { control: control.into(), touch: 0, x: 0.0, y: 0.0 });
    app.finger_up(0)
}

fn down(key: &str) -> Do {
    Do::Press(key.into())
}

fn up(key: &str) -> Do {
    Do::Release(key.into())
}

fn look(app: &App, control: &str) -> Look {
    app.controls().iter().find(|c| c.id == control).unwrap_or_else(|| panic!("no {control}")).look
}

#[test]
fn a_button_holds_its_key() {
    let mut app = playing("Shooter");
    assert_eq!(button(&mut app, "south", true), [down("Space")]);
    assert_eq!(button(&mut app, "south", true), []);
    assert_eq!(button(&mut app, "east", true), [down("C")]);
    assert_eq!(button(&mut app, "south", false), [up("Space")]);
    assert_eq!(button(&mut app, "paddle-1", true), [], "one without a key");
    // two buttons for the same key
    app.sets.set_mut().buttons.get_mut("west").unwrap().keys = vec!["C".into()];
    assert_eq!(button(&mut app, "west", true), []);
    assert_eq!(button(&mut app, "east", false), []);
    assert_eq!(app.gone(1), [up("C"), Do::Draw], "it was unplugged");
}

#[test]
fn sticks_and_triggers() {
    let mut app = playing("Shooter");
    assert_eq!(tilt(&mut app, Side::Left, 0.1, -0.1), []);
    assert_eq!(tilt(&mut app, Side::Left, 0.0, -1.0), [down("W")]);
    assert_eq!(tilt(&mut app, Side::Left, 0.7, -0.7), [down("D")]);
    assert_eq!(tilt(&mut app, Side::Left, 0.0, 0.0), [up("D"), up("W")]);
    let mut pull = |to| app.pull(Pull { controller: 1, trigger: Side::Right, to });
    assert_eq!(pull(0.1), []);
    assert_eq!(pull(0.2), [down("Left click")]);
    assert_eq!(pull(0.1), [], "a finger trembles");
    assert_eq!(pull(0.0), [up("Left click")]);
}

#[test]
fn a_stick_moves_the_pointer_for_as_long_as_it_is_held() {
    let mut app = playing("Shooter");
    assert!(!app.ticks());
    assert_eq!(tilt(&mut app, Side::Right, 1.0, 0.0), []);
    assert!(app.ticks());
    // 6 steps of 180 in a second
    assert_eq!(app.tick(0.01), [Do::Move(10.8, 0.0)]);
    assert_eq!(app.tick(0.02), [Do::Move(21.6, 0.0)]);
    // the same controller a second time, as Steam shows it, is not twice as fast
    app.connected(info(2, Kind::Xbox, &["south"]));
    app.tilt(Tilt { controller: 2, stick: Side::Right, x: 1.0, y: 0.0 });
    assert_eq!(app.tick(0.01), [Do::Move(10.8, 0.0)]);
    app.gone(2);
    tilt(&mut app, Side::Right, 0.05, 0.02);
    assert!(!app.ticks());
    // without the permission it does nothing, and the keys still work
    app.may(true, true, false);
    tilt(&mut app, Side::Right, 1.0, 0.0);
    assert!(!app.ticks());
    assert_eq!(button(&mut app, "south", true), [down("Space")]);
}

#[test]
fn a_stick_turns_the_wheel() {
    let mut app = playing("Desktop");
    tilt(&mut app, Side::Right, 0.0, 1.0);
    let steps: i32 = (0..100)
        .flat_map(|_| app.tick(0.01))
        .map(|d| match d {
            Do::Scroll(0, y) => y,
            other => panic!("{other:?}"),
        })
        .sum();
    assert!((14..=15).contains(&steps), "6 times 2.5 in a second, not {steps}");
}

#[test]
fn what_a_button_does_with_its_key() {
    let mut app = playing("Shooter");
    let way = |app: &mut App, way| app.sets.set_mut().buttons.get_mut("south").unwrap().way = way;
    way(&mut app, Way::Stays);
    assert_eq!(button(&mut app, "south", true), [down("Space")]);
    assert_eq!(button(&mut app, "south", false), []);
    assert_eq!(button(&mut app, "south", true), [up("Space")]);
    button(&mut app, "south", false);
    way(&mut app, Way::Once);
    assert_eq!(button(&mut app, "south", true), [down("Space")]);
    assert_eq!(app.tick(0.03), []);
    assert_eq!(app.tick(0.03), [up("Space")], "and the button is still held");
    button(&mut app, "south", false);
    assert!(!app.ticks());
    way(&mut app, Way::Repeats);
    let mut all = button(&mut app, "south", true);
    for _ in 0..100 {
        all.extend(app.tick(0.01));
    }
    let times = all.iter().filter(|d| **d == down("Space")).count();
    assert!((10..=11).contains(&times), "{times} times in a second");
    all.extend(button(&mut app, "south", false));
    assert_eq!(all.last(), Some(&up("Space")));
    assert!(!app.ticks());
}

#[test]
fn changing_what_a_button_does() {
    let mut app = playing("Shooter");
    button(&mut app, "south", true);
    let opened = tap(&mut app, "open");
    assert_eq!(opened, [up("Space"), Do::Draw], "on the pages nothing is pressed");
    button(&mut app, "south", false);
    assert_eq!(app.page, Page::Controller, "that one was still held from before");
    // on the picture it lights up, and the page about it opens
    button(&mut app, "east", true);
    assert_eq!((look(&app, "part east"), look(&app, "part south")), (Look::Pressed, Look::Plain));
    button(&mut app, "east", false);
    assert_eq!(app.page, Page::Button("east".into(), Tab::Usual));
    assert_eq!(look(&app, "key C"), Look::Marked);
    tap(&mut app, "key Ctrl");
    tap(&mut app, "key S");
    let keys = |app: &App, button: &str| app.sets.set().buttons.get(button).map(|a| a.keys.join("+"));
    assert_eq!(keys(&app, "east").as_deref(), Some("Ctrl+S"), "another key takes the place of the first");
    assert_eq!(tap(&mut app, "way Repeats"), [Do::Draw, Do::Keep]);
    tap(&mut app, "tab mouse");
    tap(&mut app, "key Right click");
    assert_eq!(keys(&app, "east").as_deref(), Some("Ctrl+Right click"));
    tap(&mut app, "key Next set");
    assert_eq!(keys(&app, "east").as_deref(), Some("Next set"));
    tap(&mut app, "nothing");
    assert_eq!(keys(&app, "east"), None);
    // a finger on an arm of the cross
    tap(&mut app, "back");
    app.finger_down(&Touch { control: "cross".into(), touch: 0, x: -40.0, y: 9.0 });
    app.finger_up(0);
    assert_eq!(app.page, Page::Button("left".into(), Tab::Usual));
    tap(&mut app, "key Z");
    // a trigger is a button here too
    app.pull(Pull { controller: 1, trigger: Side::Left, to: 1.0 });
    app.pull(Pull { controller: 1, trigger: Side::Left, to: 0.0 });
    assert_eq!(app.page, Page::Button("left-trigger".into(), Tab::Usual));
    tap(&mut app, "pull All the way");
    assert_eq!(app.sets.set().pull, 0.9);
    tap(&mut app, "back");
    tap(&mut app, "done");
    assert_eq!(button(&mut app, "left", true), [down("Z")]);
    assert_eq!(button(&mut app, "east", true), []);
}

#[test]
fn changing_what_a_stick_does() {
    let mut app = playing("Shooter");
    tap(&mut app, "open");
    tap(&mut app, "stick left");
    tap(&mut app, "arrows");
    tap(&mut app, "place 1");
    tap(&mut app, "key Q");
    assert_eq!(app.sets.set().left.keys, ["Up", "Q", "Down", "Right"]);
    tap(&mut app, "place 3");
    tap(&mut app, "tab mouse");
    tap(&mut app, "key Wheel down");
    assert_eq!(app.sets.set().left.keys[3], "Wheel down");
    tap(&mut app, "back");
    tap(&mut app, "ways");
    assert!(app.sets.set().left.four);
    tap(&mut app, "job Pointer");
    (0..30).for_each(|_| drop(tap(&mut app, "faster")));
    (0..30).for_each(|_| drop(tap(&mut app, "rest-less")));
    tap(&mut app, "flip");
    let left = &app.sets.set().left;
    assert_eq!((left.job, left.speed, left.rest, left.flip), (Job::Pointer, 20.0, 0.1, true));
    // it can be tried there, and moves nothing
    tilt(&mut app, Side::Left, 0.0, 0.8);
    assert_eq!(look(&app, "counts"), Look::Marked);
    assert!(!app.ticks());
    tap(&mut app, "job Nothing");
    tap(&mut app, "back");
    tap(&mut app, "done");
    assert_eq!(tilt(&mut app, Side::Left, 1.0, 0.0), []);
}

#[test]
fn sets() {
    let mut app = playing("Shooter");
    // from the controller, while a key is down
    app.sets.set_mut().buttons.get_mut("up").unwrap().keys = vec![names::NEXT_SET.into()];
    button(&mut app, "south", true);
    let what = button(&mut app, "up", true);
    assert_eq!(what, [up("Space"), Do::Draw, Do::Keep], "and what is held does not press the keys of the new one");
    assert_eq!((app.sets.now, look(&app, "name")), (1, Look::Marked));
    assert!((0..200).any(|_| app.tick(0.01) == [Do::Draw]), "the name goes again");
    assert!(app.controls().iter().all(|c| c.id != "name"));
    button(&mut app, "south", false);
    assert_eq!(button(&mut app, "south", true), [down("Left click")]);

    tap(&mut app, "open");
    tap(&mut app, "sets");
    tap(&mut app, "set 0");
    tap(&mut app, "copy");
    assert_eq!((app.sets.sets.len(), app.sets.now, app.sets.set().name.as_str()), (3, 2, "Shooter 2"));
    tap(&mut app, "new");
    tap(&mut app, "ready Minecraft");
    tap(&mut app, "copy");
    assert_eq!(app.sets.set().name, "Minecraft 2");
    tap(&mut app, "copy");
    assert_eq!(app.sets.set().name, "Minecraft 3", "and not Minecraft 22");
    tap(&mut app, "rename");
    tap(&mut app, "clear");
    for key in ["Space", "M", "Y", "Space", "G", "A", "M", "E", "S", "Backspace"] {
        tap(&mut app, &format!("key {key}"));
    }
    assert_eq!(app.sets.set().name, "My Game");
    tap(&mut app, "back");
    while app.sets.sets.len() < MOST_SETS {
        tap(&mut app, "copy");
    }
    assert!(app.controls().iter().all(|c| c.id != "new" && c.id != "copy"));
    while app.sets.sets.len() > 1 {
        tap(&mut app, "remove");
    }
    assert!(app.controls().iter().all(|c| c.id != "remove"));
}

#[test]
fn turned_off_it_leaves_the_controller_alone() {
    let mut app = playing("Shooter");
    tap(&mut app, "open");
    tap(&mut app, "switch");
    assert_eq!(tap(&mut app, "done"), [Do::Listen(None), Do::Draw]);
    assert!(app.pads.is_empty());
    assert!(app.controls().iter().any(|c| c.id == "open"), "there is a way back");
    assert_eq!(tap(&mut app, "open"), [Do::Listen(Some(false)), Do::Draw]);
    tap(&mut app, "options");
    assert_eq!(tap(&mut app, "alone yes"), [Do::Listen(Some(true)), Do::Draw, Do::Keep]);
    tap(&mut app, "button no");
    tap(&mut app, "back");
    tap(&mut app, "switch");
    tap(&mut app, "done");
    assert!(app.controls().iter().any(|c| c.id == "open"), "without a controller it is always there");
    app.connected(info(1, Kind::Xbox, &BUTTONS[..20]));
    assert_eq!(app.controls(), []);
    // and then the controller itself opens the page
    button(&mut app, "select", true);
    button(&mut app, "start", true);
    (0..50).for_each(|_| drop(app.tick(0.01)));
    button(&mut app, "south", true);
    assert_eq!(app.page, Page::Play);
    (0..50).for_each(|_| drop(app.tick(0.01)));
    assert_eq!(app.page, Page::Controller);
    ["select", "start", "south"].iter().for_each(|b| drop(button(&mut app, b, false)));
    assert_eq!(app.page, Page::Controller, "letting go chooses none of them");
    assert_eq!(button(&mut app, "guide", true), [Do::Draw]);
}

#[test]
fn without_a_permission() {
    let mut app = App::new(Sets::default());
    assert_eq!(app.may(false, true, true), [Do::Draw]);
    assert_eq!(app.controls()[0].label, "Not allowed");
    assert_eq!(app.may(true, false, true), [Do::Listen(Some(false)), Do::Draw]);
    assert_eq!(app.controls()[0].label, "Keys are off");
    app.connected(info(1, Kind::Xbox, &["south"]));
    assert_eq!(button(&mut app, "south", true), []);
    assert_eq!(app.may(true, true, true), [down("Space"), Do::Draw]);
    // Zohara let go of it already, and saying so again does no harm
    assert_eq!(app.may(false, true, true), [up("Space"), Do::Draw]);
    assert_eq!(app.may(true, true, true), [Do::Listen(Some(false)), Do::Draw], "it has to ask again");
}

/// Every page, on small and large screens: Zohara takes all of it, and nothing lies on anything else.
#[test]
fn every_page_fits_on_the_screen() {
    let mut pages = vec![Page::Play, Page::Controller, Page::Sets, Page::Ready, Page::Name, Page::Options];
    for tab in [Tab::Usual, Tab::Rarer, Tab::Mouse] {
        pages.extend(["south", "left-trigger", "up"].map(|b| Page::Button(b.into(), tab)));
        pages.push(Page::StickKey(Side::Left, 3, tab));
    }
    pages.extend([Side::Left, Side::Right].map(Page::Stick));
    let all: Vec<&str> = BUTTONS.to_vec();
    for size in [(1280.0, 720.0), (1366.0, 768.0), (1920.0, 1080.0), (3840.0, 2160.0), (800.0, 480.0), (800.0, 1280.0)]
    {
        for kind in [Kind::Xbox, Kind::Playstation, Kind::Nintendo, Kind::Other] {
            for (page, ready) in pages.iter().flat_map(|p| READY.map(|r| (p, r))) {
                let mut app = playing(ready);
                app.screen(size.0, size.1);
                app.connected(info(2, kind, if kind == Kind::Other { &all } else { &all[..20] }));
                while page == &Page::Sets && app.sets.sets.len() < MOST_SETS {
                    let one = app.sets.set().clone();
                    app.sets.sets.push(one);
                }
                app.page = page.clone();
                let controls = app.controls();
                let scene = Scene { controls: controls.clone() };
                assert_eq!(scene.check(Some(size)), Ok(()), "{page:?} {size:?}");
                if size.0 < 1280.0 {
                    continue;
                }
                let edges = |c: &Control| {
                    let (x, y, w, h) = c.place(size);
                    (x, y, x + w, y + h)
                };
                for (n, a) in controls.iter().enumerate() {
                    for b in &controls[..n] {
                        // round ones may reach into the corners of each other
                        let (p, q) = (edges(a), edges(b));
                        let apart =
                            |far: f64| p.0 >= q.2 - far || q.0 >= p.2 - far || p.1 >= q.3 - far || q.1 >= p.3 - far;
                        let round = a.color.is_some() || b.color.is_some() || kind == Kind::Nintendo;
                        assert!(
                            apart(if round { 1.0 } else { 0.1 }),
                            "{page:?} {kind:?} {size:?}: {} on {}",
                            a.id,
                            b.id
                        );
                    }
                }
            }
        }
    }
    assert_eq!(ACTS.len(), 11);
}
