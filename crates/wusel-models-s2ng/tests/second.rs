// SPDX-License-Identifier: GPL-3.0-or-later

//! What a match of the second game becomes, told picture by picture. It takes the 10th Anniversary
//! (`WUSEL_DATA_S2NG`), The Settlers IV (`WUSEL_DATA`), the free models (`WUSEL_DATA_3D`) and a graphics
//! card: without them there is nothing to test.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};

use wusel_formats_s2::content::{Building, Good, Job, MapPicture, Nation};
use wusel_formats_s2::terrain::Landscape;
use wusel_gpu::gpu::Gpu;
use wusel_gpu3d::moving::Cut;
use wusel_gpu3d::{Eye, Mover, Place, Renderer, Slant, View};
use wusel_models_s2ng::Tenth;
use wusel_view_3d::free::Files;
use wusel_view_3d::maps;
use wusel_view_3d::pick::Under;
use wusel_view_3d::second::{Choice, Second, folk, homes, house, names, trade, ware};
use wusel_view_3d::set::On;
use wusel_view_3d::terms::{Beast, Doing, Folk, House, Puff, Who};
use wusel_view_3d::view::{Played, Sources};
use wusel_view_s2::look::*;
use wusel_view_s2::scene::{Fog, Grid, Land, Player, RoadKind, Scene, Thing, Way, What};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIZE: (u16, u16) = (32, 32);
const COLOURS: [[u8; 3]; 4] = [[36, 72, 200], [214, 40, 28], [236, 196, 40], [40, 140, 50]];

/// A meadow with all four peoples on it, and nothing else.
fn meadow() -> Scene {
    let players = (0..4).map(|i| Player::new(Nation::ALL[i], COLOURS[i])).collect();
    Scene::new(Land::new(Landscape::Greenland, SIZE.0, SIZE.1, 8), players)
}

fn open() -> Option<(Gpu, Played)> {
    let [tenth, fourth, free] = ["WUSEL_DATA_S2NG", "WUSEL_DATA", "WUSEL_DATA_3D"].map(std::env::var_os);
    let (tenth, fourth) = (tenth?, fourth?);
    let gpu = Gpu::new(None, Gpu::instance(None)).ok()?;
    let files = Files::folder(free?);
    let tenth = Tenth::open(tenth).expect("the game's files");
    let ours = tenth.painted(files.clone());
    let sources = Sources::new(vec![Box::new(tenth), Box::new(ours)], Path::new(&fourth), files);
    let renderer = Renderer::new(&gpu, FORMAT);
    let played = Played::new(&gpu, renderer, &sources, &meadow(), &Choice::default()).expect("a meadow");
    Some((gpu, played))
}

/// The same for all tests, one after the other: it takes a while to read. Each begins with an empty meadow.
fn played() -> Option<MutexGuard<'static, Option<(Gpu, Played)>>> {
    static PLAYED: OnceLock<Mutex<Option<(Gpu, Played)>>> = OnceLock::new();
    let mut there = PLAYED.get_or_init(|| Mutex::new(open())).lock().unwrap_or_else(|e| e.into_inner());
    let (_, played) = there.as_mut()?;
    // (long after whatever was before, and then back)
    played.tell(&Scene { time: 1_000_000, ..meadow() });
    played.tell(&Scene { time: 0, ..meadow() });
    Some(there)
}

macro_rules! played {
    ($it:ident) => {
        let Some(mut there) = played() else { return };
        let $it = &mut there.as_mut().expect("it is there").1;
    };
}

fn thing(x: u16, y: u16, what: What) -> Thing {
    Thing { x, y, player: 0, number: 0, what }
}

fn at(time: f32, things: Vec<Thing>) -> Scene {
    Scene { time: (time * 1e3) as u32, things, ..meadow() }
}

fn progress(done: f32, length: f32) -> Progress {
    Progress::new((done * 1e3) as u32, (length * 1e3) as u32)
}

fn home(played: &Played, building: Building) -> usize {
    played.stage.stock.home(Folk::Roman, house(building)).expect("a model")
}

/// What stands around, by kind.
fn standing(played: &mut Played) -> BTreeMap<usize, usize> {
    let mut all = BTreeMap::new();
    played.show.crowd.each([-1e3; 2], [1e3; 2], |kind, _| *all.entry(kind).or_default() += 1);
    all
}

/// The same with where it stands.
fn places(played: &mut Played) -> BTreeSet<(usize, [i32; 3])> {
    let mut all = BTreeSet::new();
    played.show.crowd.each([-1e3; 2], [1e3; 2], |kind, place| {
        all.insert((kind, place.at.map(|v| (v * 100.0).round() as i32)));
    });
    all
}

fn figure(played: &Played, figure: usize) -> Option<Mover> {
    played.stage.movers().iter().find(|m| m.figure == figure).copied()
}

#[test]
fn every_word_of_the_second_game_has_its_own_thing() {
    // Whoever looks the same in the lists of this game would be a mistake in the table
    let houses: BTreeSet<_> = Building::ALL.map(house).into();
    assert_eq!(houses.len(), Building::ALL.len());
    let trades: BTreeSet<_> = Job::ALL.map(trade).into();
    assert_eq!(trades.len(), Job::ALL.len());
    // (each people has its own shield there)
    let wares: BTreeSet<_> = Good::ALL.map(ware).into();
    assert!(Good::ALL.len() - wares.len() <= 3, "{} wares for {}", wares.len(), Good::ALL.len());

    played!(played);
    let cast = Second::cast(&meadow(), &[Folk::Roman, Folk::African, Folk::Chinese], &Choice::default());
    for nation in Nation::ALL {
        let by = cast.iter().find(|(f, _)| *f == folk(nation)).expect("somebody shows them").1;
        for building in Building::ALL {
            let home = played.stage.stock.home(by, house(building)).expect("a model");
            assert_eq!(played.stage.stock.homes[home].shown, house(building), "for {by:?}");
        }
        for job in Job::ALL {
            assert!(played.stage.cast.body(Who::Person(by, trade(job))).is_some(), "{by:?} {job:?}");
        }
        assert!(played.stage.cast.body(Who::Ship(by)).is_some() && played.stage.cast.ship_site(by).is_some());
    }
    for good in Good::ALL {
        assert!(played.stage.stock.ware(ware(good), (0, 0), [0.0; 2], |_, _| 0.0).is_some(), "{good:?} lies there");
        assert!(played.stage.cast.load(On::Boat, ware(good)).is_some(), "{good:?} in a boat");
        let body = played.stage.cast.body(Who::Person(Folk::Roman, trade(Job::Builder))).expect("a builder");
        assert!(played.stage.cast.act(body, Doing::Walk, Some(ware(good))).holds.is_some(), "{good:?} is carried");
    }
}

#[test]
fn animals_the_tenth_lacks_are_ours() {
    played!(played);
    let own = [Beast::Rabbit, Beast::Deer, Beast::Fox, Beast::Sheep, Beast::Bear, Beast::Duck].map(Who::Beast);
    let bodies: BTreeSet<usize> = own.iter().map(|who| played.stage.cast.body(*who).unwrap_or_else(|| panic!("no {who:?}"))).collect();
    assert_eq!(bodies.len(), own.len(), "one stands in for another");
    // A fox walks as fast as its feet go, and a dead one lies there
    let fox = |pose| {
        let animal = NatureInfo::Animal { species: Species::Fox, direction: Direction::East, pose, fading: None };
        vec![thing(9, 9, What::Nature(animal, None))]
    };
    let body = played.stage.cast.body(Who::Beast(Beast::Fox)).unwrap();
    assert!(played.stage.cast.act(body, Doing::Walk, None).motion.stride > 0.5);
    played.tell(&at(1.0, fox(AnimalPose::Stand)));
    let stands = played.stage.movers().to_vec();
    played.tell(&at(2.0, fox(AnimalPose::Dead)));
    let lies = played.stage.movers().to_vec();
    assert!(!stands.is_empty() && stands.len() == lies.len() && stands[0].figure == lies[0].figure);
    assert_ne!(stands[0].step, lies[0].step);
}

#[test]
fn a_door_opens_and_closes() {
    played!(played);
    let tell = |played: &mut Played, time: f32, door_open: bool| {
        let info = BuildingInfo { door_open, staffed: true, ..BuildingInfo::new(Building::Sawmill, Nation::Romans) };
        played.tell(&at(time, vec![thing(10, 10, What::Building(info))]));
        let door = played.stage.cast.rooms[home(played, Building::Sawmill)].door.clone().expect("it has a door");
        (figure(played, door.figure).expect("the door is there").step, door)
    };
    let (step, door) = tell(played, 10.0, false);
    let [opens, closes] = [door.motions[0], door.motions[1]];
    assert_eq!((step.clip, step.time), (door.still, 0.0));
    let (step, _) = tell(played, 10.1, true);
    assert_eq!((step.clip, step.time), (opens.clip, 0.0));
    let half = opens.seconds / 2.0;
    let (step, _) = tell(played, 10.1 + half, true);
    assert_eq!(step.clip, opens.clip);
    assert!((step.time - half).abs() < 0.01, "{step:?}");
    // It hasn't opened all the way: it swings back from there
    let (step, _) = tell(played, 10.1 + half, false);
    assert_eq!(step.clip, closes.clip);
    assert!((step.time - closes.seconds / 2.0).abs() < 0.02, "{step:?}");
    let (step, _) = tell(played, 30.0, false);
    assert_eq!((step.clip, step.time), (closes.clip, closes.seconds));
}

#[test]
fn a_house_that_works_smokes_until_it_stops() {
    played!(played);
    let tell = |played: &mut Played, time: f32, work: Option<f32>| {
        let work = work.map(|since| progress(since, 20.0));
        let info = BuildingInfo { work, staffed: true, productivity: 100, ..BuildingInfo::new(Building::Bakery, Nation::Romans) };
        played.tell(&at(time, vec![thing(10, 10, What::Building(info))]));
        played.stage.clouds().len()
    };
    let room = &played.stage.cast.rooms[home(played, Building::Bakery)];
    assert!(!room.bursts.is_empty(), "a bakery has a chimney");
    assert_eq!(tell(played, 10.0, None), 0);
    let most = (1..=19).map(|since| tell(played, 10.0 + since as f32, Some(since as f32))).max();
    assert!(most > Some(0));
    // What is in the air stays there for a while, but nothing new comes
    let ended = |played: &Played| played.stage.clouds().iter().all(|c| c.ended.is_some_and(|e| e <= c.age));
    tell(played, 29.5, None);
    assert!(ended(played), "{:?}", played.stage.clouds());
}

#[test]
fn a_house_grows_and_falls() {
    played!(played);
    let empty = places(played);
    let (x, y) = (10, 10);
    let home = home(played, Building::Watchtower);
    let kind = played.stage.stock.homes[home].kind;
    let building = |stage| What::Building(BuildingInfo { stage, ..BuildingInfo::new(Building::Watchtower, Nation::Romans) });
    let tell = |played: &mut Played, time: f32, what: What| played.tell(&at(time, vec![thing(x, y, what)]));

    let mut top = 0.0;
    for (i, (frame, walls)) in [(30, 0), (100, 0), (100, 30), (100, 80)].into_iter().enumerate() {
        tell(played, 1.0 + i as f32, building(Stage::Construction { boards: 3, stones: 2, frame, walls }));
        assert!(!standing(played).contains_key(&kind), "it isn't done yet");
        let room = &played.stage.cast.rooms[home];
        let site = room.site.as_ref().expect("a frame around it");
        assert!(figure(played, site.figure).is_some());
        let whole = figure(played, room.whole);
        assert_eq!(whole.is_some(), walls > 0);
        if let Some(Cut::Above(higher)) = whole.and_then(|w| w.cut) {
            assert!(higher > top, "it grows");
            top = higher;
        }
    }
    assert!(top > 0.0);

    tell(played, 10.0, building(Stage::Finished));
    assert_eq!(standing(played).get(&kind), Some(&1));
    assert!(figure(played, played.stage.cast.rooms[home].whole).is_none());

    // It falls in, in a lot of dust, and leaves a ruin for as long as it is told
    let walls = played.stage.cast.rooms[home].walls;
    let mut before = f32::MAX;
    for since in [0.1, 0.6, 1.2, 2.0] {
        tell(played, 20.0 + since, What::Fire(FireInfo { large: true, progress: progress(since, 30.0) }));
        assert!(!standing(played).contains_key(&kind));
        let high = figure(played, walls).expect("it sinks").place.at[1];
        assert!(high < before);
        before = high;
        let dust = played.stage.air.as_ref().and_then(|air| air.puff(Puff::Collapse)).expect("dust");
        assert_eq!(played.stage.clouds().iter().filter(|c| c.effect == dust).count(), 1, "after {since} s");
    }
    tell(played, 25.0, What::Fire(FireInfo { large: true, progress: progress(5.0, 30.0) }));
    assert!(figure(played, walls).is_none());
    let ruin: Vec<_> = places(played).difference(&empty).copied().collect();
    assert_eq!(ruin.len(), 1, "{ruin:?}");
    played.tell(&at(60.0, Vec::new()));
    assert_eq!(places(played), empty);
}

#[test]
fn the_first_night_is_spent_in_a_tent() {
    played!(played);
    let empty = standing(played);
    let kinds = |played: &Played, house| {
        let home = &played.stage.stock.homes[played.stage.stock.home(Folk::Roman, house).expect("a model")];
        (home.kind, home.shown, home.home.flags.len())
    };
    let (castle, _, none) = kinds(played, House::Headquarters);
    let (tent, shown, flags) = kinds(played, House::Tent);
    assert_eq!((shown, none, flags), (House::Tent, 0, 1));
    let tell = |played: &mut Played, stage| {
        let info = BuildingInfo { stage, ..BuildingInfo::new(Building::Headquarters, Nation::Romans) };
        played.tell(&at(1.0, vec![thing(10, 10, What::Building(info))]));
        standing(played)
    };
    let there = tell(played, Stage::Tent);
    assert_eq!((there.get(&tent), there.get(&castle)), (Some(&1), None));
    assert_eq!(there.values().sum::<usize>(), empty.values().sum::<usize>() + 2, "the tent and its flag");
    // The next mission begins in the same place
    let there = tell(played, Stage::Finished);
    assert_eq!((there.get(&tent), there.get(&castle)), (None, Some(&1)));
}

#[test]
fn knights_live_in_a_castle_of_their_own() {
    let first = Scene::new(Land { grid: Grid::FIRST, ..Land::new(Landscape::Greenland, SIZE.0, SIZE.1, 8) }, vec![]);
    let (first, second) = (homes(&first), homes(&meadow()));
    assert!(first.contains(&House::KnightsCastle) && !first.contains(&House::Headquarters) && !first.contains(&House::Tent));
    assert!(second.contains(&House::Headquarters) && second.contains(&House::Tent) && !second.contains(&House::KnightsCastle));
}

/// The first game counts its ground and what lies about by numbers of its own.
#[test]
fn the_land_of_the_first_game_is_its_own() {
    use wusel_formats_s1::map::{Map, MapNumber, Size};
    let first = maps::Game::First;
    let kinds = (0..16).map(|kind| format!("{:?}", first.ground(Landscape::Greenland, kind))).collect::<BTreeSet<_>>();
    assert_eq!(first.ground(Landscape::Greenland, 5), maps::Game::Second.ground(Landscape::Greenland, 8));
    assert_eq!(kinds.len(), 5, "water, meadow, sand, rock and snow: {kinds:?}");
    // Whatever stands on its worlds is found among what is read for a match there.
    let land = Land { grid: Grid::FIRST, ..Land::new(Landscape::Greenland, SIZE.0, SIZE.1, 5) };
    let names = names(&land).collect::<BTreeSet<_>>();
    let world = Map::generate(MapNumber::from_digits(8667715887436237).expect("a world"), Size::MISSION);
    let mut lie = 0;
    for object in world.cells.iter().map(|cell| cell.object) {
        if let Some(what) = first.lying(MapPicture::First(object.into())) {
            assert!(names.contains(what.file), "{object}: {}", what.file);
            lie += 1;
        }
    }
    assert!(lie > 100, "{lie} things");
}

#[test]
fn whatever_lies_about_in_the_second_game_is_there() {
    use wusel_formats_s2::map::{Map, Object};
    played!(played);
    for what in maps::all_lying() {
        assert!(!played.stage.stock.nature(what.file).is_empty(), "{}", what.file);
    }
    // And its maps have nothing else (`WUSEL_DATA_S2`)
    let Some(second) = std::env::var_os("WUSEL_DATA_S2") else { return };
    let mut folders = std::env::split_paths(&second).collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let map = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("swd") || e.eq_ignore_ascii_case("wld"));
            let Some(map) = map.then(|| Map::open(&path).ok()).flatten() else { continue };
            let (width, height) = (map.header.width, map.header.height);
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                if let Some(Object::Decoration { picture, .. }) = map.object(x, y)
                    && seen.insert(format!("{picture:?}"))
                {
                    assert!(maps::Game::Second.lying(picture).is_some(), "{picture:?} at {x}, {y} of {}", path.display());
                }
            }
        }
    }
    assert!(seen.len() > 40, "{} pictures", seen.len());
}

#[test]
fn whatever_is_no_longer_told_is_gone() {
    played!(played);
    let empty = places(played);
    let mut goods = [None; 8];
    goods[..5].copy_from_slice(&[Good::Wood, Good::Wood, Good::Stones, Good::Fish, Good::Coins].map(Some));
    let person = SettlerInfo {
        person: Person::Carrier { fat: false },
        nation: Nation::Romans,
        carrying: Some(Good::Boards),
        direction: Direction::East,
        pose: Pose::Walk { cycle: 0.0 },
        armored: false,
        clothes: None,
        load: None,
    };
    let everything = |time| {
        let mut scene = at(time, vec![
            thing(4, 4, What::Building(BuildingInfo::new(Building::Headquarters, Nation::Romans))),
            thing(5, 5, What::Flag { kind: FlagKind::Normal, goods }),
            thing(8, 8, What::Nature(NatureInfo::Tree { kind: 0, phase: TreePhase::Grown }, None)),
            thing(12, 8, What::Nature(NatureInfo::Granite { kind: 0, size: 5 }, None)),
            thing(14, 8, What::Nature(NatureInfo::Grain { kind: 0, size: 3, growing: None }, None)),
            thing(6, 5, What::Settler(person, Some(Way::ToNext(0.5)))),
            thing(20, 20, What::ShipSite(50)),
        ]);
        scene.land.set_road(5, 5, Direction::East, Some(RoadKind::Normal));
        scene.land.owners = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| u8::from(x < 16 && y < 16))).collect();
        scene.land.set_stones();
        scene
    };
    played.tell(&everything(10.0));
    let there = places(played);
    assert!(there.len() > empty.len());
    let flag = played.stage.stock.flag([0.0; 3], COLOURS[0]).expect("a flag").0;
    assert_eq!(standing(played).get(&flag), Some(&1));
    let carrier = played.stage.movers().iter().find(|m| m.holds.is_some());
    assert!(carrier.is_some(), "somebody carries boards");
    let ship = played.stage.cast.ship_site(Folk::Roman).expect("ships are built").figure;
    assert!(figure(played, ship).is_some());

    // The same once more changes nothing, and neither does it to go on the next moment
    played.tell(&everything(10.0));
    assert_eq!(places(played), there);
    played.tell(&everything(10.04));
    assert_eq!(places(played), there);

    played.tell(&at(11.0, Vec::new()));
    assert_eq!(places(played), empty);
    assert!(played.stage.movers().is_empty());
}

#[test]
fn what_stands_in_rows_that_are_not_told_stays() {
    played!(played);
    let empty = places(played);
    let tree = |x, y| thing(x, y, What::Nature(NatureInfo::Tree { kind: 0, phase: TreePhase::Grown }, None));
    let pile = thing(20, 20, What::Nature(NatureInfo::Pile(PileInfo::Cover(100)), None));
    let house = thing(6, 24, What::Building(BuildingInfo::new(Building::Well, Nation::Romans)));
    played.tell(&at(1.0, vec![tree(4, 4), tree(12, 12), pile, house]));
    let all = places(played);
    let far = |all: &BTreeSet<(usize, [i32; 3])>| all.iter().filter(|t| !empty.contains(*t)).count();

    // Trees and piles may be left out in other rows, houses may not
    played.tell_on(&at(1.1, vec![tree(4, 4), house]), 0..8);
    assert_eq!(places(played), all);
    played.tell_on(&at(1.2, vec![house]), 0..8);
    let fewer = places(played);
    assert!(fewer.is_subset(&all) && far(&fewer) < far(&all), "the tree in one of the rows is gone");
    played.tell_on(&at(1.3, vec![house]), 8..16);
    let fewest = places(played);
    assert!(fewest.is_subset(&fewer) && far(&fewest) < far(&fewer), "and now the other one");
    played.tell_on(&at(1.4, Vec::new()), 0..8);
    let pile_only = places(played);
    played.tell_on(&at(1.5, Vec::new()), 16..32);
    assert!(pile_only.len() >= places(played).len());
    assert_eq!(places(played), empty);

    // One that begins to fall makes room at once
    played.tell(&at(2.0, vec![tree(4, 4), tree(12, 12)]));
    let there = standing(played).values().sum::<usize>();
    let falls = thing(12, 12, What::Nature(NatureInfo::Tree { kind: 0, phase: TreePhase::Falling(progress(0.1, 2.4)) }, None));
    played.tell_on(&at(2.1, vec![falls]), 24..32);
    assert_eq!(standing(played).values().sum::<usize>(), there - 1);
    assert_eq!(played.stage.movers().len(), 1);
}

#[test]
fn nobody_sees_through_the_fog() {
    played!(played);
    let empty = places(played);
    let person = SettlerInfo {
        person: Person::Worker(Job::Builder),
        nation: Nation::Romans,
        carrying: None,
        direction: Direction::East,
        pose: Pose::Stand,
        armored: false,
        clothes: None,
        load: None,
    };
    let scene = |time, fog| {
        let things = vec![
            thing(10, 10, What::Building(BuildingInfo { door_open: true, ..BuildingInfo::new(Building::Sawmill, Nation::Romans) })),
            thing(12, 12, What::Settler(person, None)),
        ];
        let mut scene = at(time, things);
        scene.land.fog.fill(fog);
        scene
    };
    played.tell(&scene(1.0, Fog::Unseen));
    assert!(played.stage.movers().is_empty());
    assert_eq!(standing(played).get(&played.stage.stock.homes[home(played, Building::Sawmill)].kind), None);
    // (its yard is there already)
    played.tell(&at(1.5, Vec::new()));
    assert_eq!(places(played), empty);

    played.tell(&scene(2.0, Fog::Seen));
    let home = home(played, Building::Sawmill);
    let room = &played.stage.cast.rooms[home];
    let builder = played.stage.cast.somebody(played.stage.cast.body(Who::Person(Folk::Roman, trade(Job::Builder))).expect("a builder")).figure;
    let door = room.door.clone().expect("a door");
    assert_eq!(figure(played, door.figure).map(|m| m.step.clip), Some(door.still), "one remembers the house, not what goes on there");
    assert!(figure(played, builder).is_none());
    assert_eq!(standing(played).get(&played.stage.stock.homes[home].kind), Some(&1));

    played.tell(&scene(3.0, Fog::Visible));
    assert!(figure(played, builder).is_some());
}

#[test]
fn whoever_is_too_small_to_be_seen_is_not_there() {
    let Some(mut there) = played() else { return };
    let (gpu, played) = there.as_mut().expect("it is there");
    let builder = SettlerInfo {
        person: Person::Worker(Job::Builder),
        nation: Nation::Romans,
        carrying: None,
        direction: Direction::East,
        pose: Pose::Stand,
        armored: false,
        clothes: None,
        load: None,
    };
    let here = |time| at(time, vec![thing(9, 9, What::Settler(builder, None))]);
    let [x, z] = played.place(9, 9);
    let middle = [x, played.show.ground().height(x, z), z];
    // (straight down: this map goes round, and from the side another of its places would be closer)
    let eye = |distance| Eye::around(middle, distance, 0.3, -1.57, 0.8).view(1.5);
    let cast = &played.stage.cast;
    let body = cast.body(Who::Person(Folk::Roman, trade(Job::Builder))).expect("a builder");
    let part = cast.moving.radius(cast.somebody(body).figure) / cast.largest[0];
    assert!(part > 0.2 && part <= 1.0, "{part}");
    // (only a picture says how fine they are)
    wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| played.draw(gpu, target, (w, h), &eye(40.0))).expect("a picture");

    let mut last = f32::MAX;
    let mut all = Vec::new();
    for (i, distance) in [20.0, 60.0, 200.0, 600.0, 2000.0, 6000.0].into_iter().enumerate() {
        let far = played.seen_from(&eye(distance), [1.0; 2])[0];
        assert!(far == last || last == f32::MAX, "it is the same wherever one looks from");
        last = far;
        played.tell(&here(1.0 + i as f32));
        // (nobody is seen from as far away as the largest of all)
        let seen = !played.stage.movers().is_empty();
        assert_eq!(seen, distance < far * part, "{distance} of {far}");
        all.push(seen);
    }
    assert!(all[0] && all[2] && !all[5], "{all:?}");

    // From straight above without any distance, and for whoever says nothing about the view
    played.seen_from(&Slant { middle, turn: 0.0, tilt: Slant::tilt_of(56.0, 28.0), zoom: 20.0 }.view([1500.0, 1000.0]), [1.0; 2]);
    played.tell(&here(10.0));
    assert_eq!(played.stage.movers().len(), 1);
    played.stage.eye = None;
    played.tell(&here(11.0));
    assert_eq!(played.stage.movers().len(), 1);
}

#[test]
fn nobody_has_to_tell_anything_while_nobody_moves() {
    let Some(mut there) = played() else { return };
    let (gpu, played) = there.as_mut().expect("it is there");
    let [x, z] = played.place(9, 9);
    let eye = |x: f32, turn: f32, distance: f32| Eye::around([x, played.show.ground().height(x, z), z], distance, turn, -1.2, 0.8).view(1.5);
    let [far, close, beside, away, turned] = [eye(x, 0.3, 700.0), eye(x, 0.3, 30.0), eye(x + 3.0, 0.3, 700.0), eye(x + 200.0, 0.3, 700.0), eye(x, 1.0, 700.0)];
    let draw = |played: &mut Played, view: &View| {
        wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| played.draw(gpu, target, (w, h), view)).expect("a picture")
    };
    let tell = |played: &mut Played, view: &View, time: f32| {
        draw(played, view);
        played.seen_from(view, [1.0; 2]);
        played.tell(&at(time, Vec::new()));
    };
    const NEXT: f32 = 1.0 / 60.0;
    tell(played, &far, 5.0);
    assert!(played.holds(&far, 5.0) && played.holds(&far, 5.0 + NEXT) && played.holds(&beside, 5.0 + NEXT));
    // Time goes on or back, the camera goes elsewhere
    assert!(!played.holds(&far, 6.0) && !played.holds(&far, 4.9));
    assert!(!played.holds(&away, 5.0 + NEXT) && !played.holds(&turned, 5.0 + NEXT) && !played.holds(&close, 5.0 + NEXT));
    std::thread::sleep(std::time::Duration::from_millis(110));
    assert!(!played.holds(&far, 5.0), "something else may have happened");
    // From close by every step is seen
    tell(played, &close, 5.0);
    assert!(!played.holds(&close, 5.0 + NEXT));
}

#[test]
fn what_stands_there_is_in_the_very_next_picture() {
    let Some(mut there) = played() else { return };
    let (gpu, played) = there.as_mut().expect("it is there");
    played.tell(&at(1.0, Vec::new()));
    let [x, z] = played.place(9, 9);
    let high = played.show.ground().height(x, z);
    let [here, there] = [[x, high, z], [x + 40.0, high, z]].map(|middle| Eye::around(middle, 60.0, 0.3, -1.2, 0.8).view(1.5));
    let look = |played: &mut Played, view: &View| {
        wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| played.draw(gpu, target, (w, h), view)).expect("a picture");
        let [many, _, stamps, _] = played.show.crowd.count();
        many + stamps
    };
    // (the lists are only made again if something is different)
    let before = [look(played, &here), look(played, &here), look(played, &there), look(played, &here)];
    assert!(before[0] == before[1] && before[0] == before[3], "{before:?}");
    let kind = played.stage.stock.border([0.0; 3], 1.0, false, COLOURS[0]).expect("a stone").0;
    played.show.crowd.put(kind, Place::new([x, high, z], 0.0, 1.0));
    assert_eq!([look(played, &here), look(played, &here)], [before[0] + 1; 2]);
    played.show.crowd.each([x - 0.1, z - 0.1], [x + 0.1, z + 0.1], |k, place| if k == kind { place.at[1] -= 500.0 });
    assert_eq!(look(played, &here), before[0]);
    played.show.crowd.take(kind, [x, z]).expect("it was there");
    assert_eq!(look(played, &here), before[0]);
}

#[test]
fn a_stone_of_the_border_makes_room() {
    played!(played);
    let stone = |played: &mut Played, x: u16, y: u16, what: Option<NatureInfo>| {
        let mut scene = at(1.0, what.map(|what| thing(x, y, What::Nature(what, None))).into_iter().collect());
        let index = scene.land.index(x, y);
        scene.land.stones[index][0] = 1;
        played.tell(&scene);
        let kind = played.stage.stock.border([0.0; 3], 1.0, false, COLOURS[0]).expect("a stone").0;
        let mut found = Vec::new();
        played.show.crowd.each([-1e3; 2], [1e3; 2], |k, place| found.extend((k == kind).then_some([place.at[0], place.at[2]])));
        assert_eq!(found.len(), 1);
        found[0]
    };
    let node = played.place(9, 9);
    let far = |at: [f32; 2]| (at[0] - node[0]).hypot(at[1] - node[1]);
    assert!(far(stone(played, 9, 9, None)) < 0.01);
    assert!(far(stone(played, 9, 9, Some(NatureInfo::Tree { kind: 0, phase: TreePhase::Grown }))) > 0.8);
    assert!(far(stone(played, 9, 9, Some(NatureInfo::Granite { kind: 0, size: 5 }))) > 1.2);
    // (a mushroom is no tree)
    assert!(far(stone(played, 9, 9, Some(NatureInfo::Decoration(MapPicture::Map(0))))) < 0.01);
    assert!(far(stone(played, 9, 9, None)) < 0.01);
}

#[test]
fn stones_stand_halfway_and_beside_roads() {
    played!(played);
    let stones = |played: &mut Played, scene: &Scene| {
        played.tell(scene);
        let kind = played.stage.stock.border([0.0; 3], 1.0, false, COLOURS[0]).expect("a stone").0;
        let mut found = Vec::new();
        played.show.crowd.each([-1e3; 2], [1e3; 2], |k, place| found.extend((k == kind).then_some([place.at[0], place.at[2]])));
        found
    };
    let mut scene = at(1.0, Vec::new());
    let index = scene.land.index(9, 9);
    scene.land.stones[index] = [1, 1, 0, 1];
    let (node, east) = (played.place(9, 9), played.place(10, 9));
    let half = [(node[0] + east[0]) / 2.0, node[1]];
    let far = |from: [f32; 2], all: &[[f32; 2]]| all.iter().map(|at| (at[0] - from[0]).hypot(at[1] - from[1])).fold(f32::MAX, f32::min);
    let all = stones(played, &scene);
    assert_eq!(all.len(), 3);
    assert!(far(node, &all) < 0.01 && far(half, &all) < 0.01, "{all:?}");

    // Nobody walks through them
    scene.land.set_road(9, 9, Direction::East, Some(RoadKind::Normal));
    let all = stones(played, &scene);
    assert_eq!(all.len(), 3);
    let beside = |at: &[f32; 2]| (at[0] - at[0].clamp(node[0], east[0])).hypot(at[1] - node[1]);
    assert!(all.iter().all(|at| beside(at) > 0.9), "{all:?}");
    assert!(far(node, &all) < 1.3 && far(half, &all) < 1.3, "{all:?}");

    // What nobody has seen does not show itself by them
    let to = scene.land.index(10, 9);
    scene.land.fog[to] = Fog::Unseen;
    assert_eq!(stones(played, &scene).len(), 2);
}

#[test]
fn a_charburners_pile_is_built_burns_and_is_carried_away() {
    played!(played);
    let empty = places(played);
    let node = played.place(9, 9);
    let mut time = 0.0;
    let mut tell = |played: &mut Played, what: NatureInfo| {
        time += 1.0;
        played.tell(&at(time, vec![thing(9, 9, What::Nature(what, None))]));
        let there: Vec<_> = places(played).difference(&empty).copied().collect();
        let [(kind, place)] = there[..] else { panic!("{what:?}: {there:?}") };
        let far = (place[0] as f32 / 100.0 - node[0]).hypot(place[2] as f32 / 100.0 - node[1]);
        assert!(far < 0.5, "{what:?} is {far} from its node");
        (kind, played.stage.clouds().iter().filter(|c| c.ended.is_none()).count())
    };
    // Everything the rules tell, one after the other: from the first logs to the ashes
    let percents = [0u8, 16, 33, 50, 66, 83];
    let mut stages: Vec<usize> = Vec::new();
    let steps = (percents.map(PileInfo::Wood).into_iter())
        .chain(percents.map(PileInfo::Cover))
        .chain([PileInfo::Smouldering])
        .chain((0..6).map(PileInfo::Uncovering))
        .chain((0..6).map(PileInfo::Harvest));
    for pile in steps {
        let (kind, smokes) = tell(played, NatureInfo::Pile(pile));
        assert_eq!(smokes, usize::from(pile == PileInfo::Smouldering), "{pile:?}");
        if stages.last() != Some(&kind) {
            stages.push(kind);
        }
    }
    stages.push(tell(played, NatureInfo::Ashes).0);
    // (the cover is whole twice: before it burns and before it is taken off)
    let different: BTreeSet<_> = stages.iter().copied().collect();
    assert_eq!((stages.len(), different.len()), (maps::STAGES + 1, maps::STAGES), "{stages:?}");

    // Whoever works on it stands beside it, not in it
    let person = SettlerInfo {
        person: Person::Worker(Job::CharBurner),
        nation: Nation::Romans,
        carrying: None,
        direction: Direction::East,
        pose: Pose::Work(Work::Level, progress(1.0, 5.0)),
        armored: false,
        clothes: None,
        load: None,
    };
    let pile = thing(9, 9, What::Nature(NatureInfo::Pile(PileInfo::Cover(50)), None));
    played.tell(&at(100.0, vec![pile, thing(9, 9, What::Settler(person, None))]));
    let body = played.stage.cast.body(Who::Person(Folk::Roman, trade(Job::CharBurner))).expect("a charburner");
    let burner = figure(played, played.stage.cast.somebody(body).figure).expect("he is there").place.at;
    assert!((2.9..4.0).contains(&(burner[0] - node[0]).hypot(burner[2] - node[1])), "{burner:?} {node:?}");
}

#[test]
fn a_pile_lies_on_level_trodden_ground_until_it_is_gone() {
    played!(played);
    // On the side of a hill, where a heap on a slope would hang in the air at one side
    let look = |played: &mut Played, time: f32, there: bool| {
        let things = there.then(|| thing(15, 9, What::Nature(NatureInfo::Pile(PileInfo::Wood(0)), None)));
        played.tell(&Scene { things: things.into_iter().collect(), ..hills(time) });
        let [x, z] = played.place(15, 9);
        let ground = played.show.ground();
        let heights = [0.0, -2.5, 2.5].map(|dx| ground.height(x + dx, z));
        (heights, ground.0.worn(x, z + 1.0))
    };
    let (before, worn) = look(played, 1.0, false);
    assert!((before[1] - before[2]).abs() > 0.5 && worn == 0.0, "{before:?} {worn}");
    let (level, worn) = look(played, 2.0, true);
    assert!(level.iter().all(|h| (h - before[0]).abs() < 0.01) && worn > 0.9, "{before:?} {level:?} {worn}");
    assert_eq!(look(played, 3.0, false), (before, 0.0));
}

#[test]
fn a_ship_grows_from_its_keel() {
    played!(played);
    let site = played.stage.cast.ship_site(Folk::Roman).expect("ships are built").clone();
    let ship = played.stage.cast.somebody(played.stage.cast.body(Who::Ship(Folk::Roman)).expect("a ship")).figure;
    let mut before = (0.0, 0.0);
    for done in [5, 20, 33, 50, 80, 99] {
        played.tell(&at(f32::from(done), vec![thing(10, 10, What::ShipSite(done))]));
        let frame = figure(played, site.figure).expect("its frame").step.time;
        let hull = match figure(played, ship).map(|m| m.cut) {
            Some(Some(Cut::Above(top))) => top,
            None => 0.0,
            other => panic!("{done}: {other:?}"),
        };
        assert!(frame >= before.0 && hull >= before.1 && (frame, hull) != before, "{done}: {frame} {hull} after {before:?}");
        before = (frame, hull);
    }
}

#[test]
fn a_felled_tree_falls_and_sinks_into_the_ground() {
    played!(played);
    let tell = |played: &mut Played, time: f32, phase| {
        played.tell(&at(time, vec![thing(10, 10, What::Nature(NatureInfo::Tree { kind: 0, phase }, None))]));
        played.stage.movers().first().map(|m| (m.lean[0].hypot(m.lean[1]), m.place.at[1]))
    };
    assert_eq!(tell(played, 1.0, TreePhase::Grown), None, "it stands with all others");
    let there = standing(played).values().sum::<usize>();
    let mut before = -1.0;
    for since in [0.0, 0.8, 1.6, 2.4] {
        let (lean, _) = tell(played, 2.0 + since, TreePhase::Falling(progress(since, 2.4))).expect("it falls");
        assert!(lean > before);
        before = lean;
    }
    assert!(before > 1.3, "it lies: {before}");
    assert_eq!(standing(played).values().sum::<usize>(), there - 1);
    let (_, high) = tell(played, 5.0, TreePhase::Lying).expect("it lies there");
    let (_, low) = tell(played, 8.0, TreePhase::Lying).expect("it still does");
    assert!(low < high - 1.0);
    assert_eq!(tell(played, 30.0, TreePhase::Lying), None);
}

const PICTURE: (u32, u32) = (300, 200);

/// Cameras of all kinds that look at a node, from different sides.
fn views(played: &Played, x: u16, y: u16) -> Vec<View> {
    let ([x, z], ground) = (played.place(x, y), played.show.ground());
    let middle = [x, ground.height(x, z), z];
    let eye = |distance, turn, tilt| Eye::over(middle, distance, turn, tilt, 0.8, |x, z| ground.height(x, z)).view(1.5);
    let slant = Slant { middle, turn: 0.0, tilt: Slant::tilt_of(56.0, 28.0), zoom: 20.0 }.view([1500.0, 1000.0]);
    vec![eye(40.0, 0.0, -0.8), eye(60.0, 2.0, -0.4), eye(25.0, 4.0, -1.5), slant]
}

/// Hills all over the map.
fn hills(time: f32) -> Scene {
    let mut scene = at(time, Vec::new());
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let far = |n: u16, middle: i32| (i32::from(n) - middle).pow(2) as f32;
            let i = scene.land.index(x, y);
            scene.land.heights[i] = 10 + (6.0 * (-(far(x, 12) + far(y, 9)) / 12.0).exp() + f32::from((x * 7 + y * 3) % 3)) as u8;
        }
    }
    scene
}

/// Whatever moves is told in these parts of the map alone: nothing that is seen may be anywhere else.
#[test]
fn the_parts_in_view_hold_all_that_is_seen() {
    played!(played);
    played.tell(&hills(1.0));
    let all: Vec<_> = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y))).collect();
    let (mut told, mut asked) = (0, 0);
    // (some of them look over the edge of the map)
    for (x, y) in [(10, 10), (0, 0), (31, 16), (15, 31)] {
        for (i, view) in views(played, x, y).iter().enumerate() {
            let sight = played.sight(view, (1500, 1000));
            let parts = sight.parts();
            for &(x, y) in &all {
                let within = |from: i32, count: u32, at: u16| (from..from + count as i32).contains(&at.into());
                let times = parts.iter().filter(|p| within(p.x, p.columns, x) && within(p.y, p.rows, y)).count();
                assert!(times == 1 || times == 0 && !sight.shows((x, y)), "camera {i}: {x},{y} is in {times} parts");
                (told, asked) = (told + times, asked + 1);
            }
        }
    }
    // (the map is hardly larger than what one sees of it)
    assert!(told < asked, "all of the {asked} nodes are told");
}

#[test]
fn the_mouse_finds_what_is_drawn_there() {
    played!(played);
    played.tell(&hills(1.0));
    const PICTURE: (u32, u32) = (1500, 1000);
    let size = [PICTURE.0 as f32, PICTURE.1 as f32];
    // (some of them look over the edge of the map)
    for (x, y) in [(10, 10), (0, 0), (31, 16), (15, 31)] {
        for (i, view) in views(played, x, y).iter().enumerate() {
            let sight = played.sight(view, PICTURE);
            let middle = sight.under([size[0] / 2.0, size[1] / 2.0]);
            assert_eq!((middle.node, middle.house), (Some((x, y)), None), "camera {i}");
            let (mut seen, mut hidden, mut others) = (0, 0, 0);
            for (x, y) in (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y))) {
                for spot in sight.spots((x, y)) {
                    let inside = (0..2).all(|i| (0.0..size[i]).contains(&spot.at[i]));
                    assert!(spot.zoom > 0.0);
                    // (nodes that are only a few pixels apart are not told apart that well, nor those one looks
                    // at from the side: a hair above the top of a hill is what lies far behind it)
                    let [_, way] = view.ray([spot.at[0] / size[0], spot.at[1] / size[1]]);
                    if !inside || spot.zoom < 0.4 || -way[1] < 0.25 * way[0].hypot(way[2]) {
                        continue;
                    }
                    let found = sight.under([spot.at[0], spot.at[1] + spot.zoom]).node;
                    if spot.hidden {
                        hidden += 1;
                    } else {
                        seen += 1;
                        others += usize::from(found != Some((x, y)));
                    }
                }
            }
            assert!(seen > 15 && hidden * 3 < seen, "camera {i}: {seen} seen, {hidden} hidden");
            // (some slopes are just as steep as one looks at them: a hair lower is the node before)
            assert!(others * 8 <= seen, "camera {i}: {others} of {seen} are others");
        }
    }
    // The sky is nothing
    let up = Eye { place: [0.0, 100.0, 0.0], turn: 0.0, tilt: 0.5, angle: 0.8 }.view(1.5);
    assert_eq!(played.sight(&up, PICTURE).under([750.0, 500.0]), Under::default());
}

#[test]
fn the_mouse_finds_houses() {
    played!(played);
    let (x, y) = (10, 10);
    let house = BuildingInfo::new(Building::Headquarters, Nation::Romans);
    played.tell(&at(1.0, vec![thing(x, y, What::Building(house))]));
    let [px, pz] = played.place(x, y);
    let up = played.show.ground().height(px, pz);
    for (i, view) in views(played, x, y).iter().enumerate() {
        // (it stands a little north of its node)
        let (at, _) = view.on([px, up + 1.0, pz - 2.0]).expect("in front of the camera");
        let at = [at[0] * PICTURE.0 as f32, at[1] * PICTURE.1 as f32];
        assert_eq!(played.sight(view, PICTURE).under(at).house, Some((x, y)), "camera {i}");
        assert_eq!(played.sight(view, PICTURE).under([2.0, 198.0]).house, None, "camera {i}");
    }
    played.tell(&at(2.0, Vec::new()));
    let view = &views(played, x, y)[0];
    assert_eq!(played.sight(view, PICTURE).under([150.0, 100.0]).house, None);
}

#[test]
fn what_one_does_not_know_is_dark() {
    let Some(mut there) = played() else { return };
    let (gpu, played) = there.as_mut().expect("it is there");
    let fog = |time, west, east| {
        let mut scene = at(time, Vec::new());
        for (i, fog) in scene.land.fog.iter_mut().enumerate() {
            *fog = if i % usize::from(SIZE.0) < 16 { west } else { east };
        }
        scene
    };
    // From above, with the line between them in the middle
    let [x, z] = played.place(16, 10);
    let view = Eye { place: [x, 60.0, z], turn: 0.0, tilt: -1.55, angle: 0.8 }.view(1.5);
    let bright = |played: &mut Played, scene: &Scene| {
        played.tell(scene);
        let pixels = wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| played.draw(gpu, target, (w, h), &view)).expect("a picture");
        let sight = played.sight(&view, PICTURE);
        // How bright it is around a node, in amounts of light
        [(13, 10), (19, 10)].map(|node| {
            let spot = sight.spots(node).next().expect("it is on the picture");
            let [x, y] = spot.at.map(|n| n as i32);
            let around = (-4..=4).flat_map(|dy| (-4..=4).map(move |dx| (x + dx, y + dy)));
            let light = |(x, y): (i32, i32)| (f32::from(pixels[((y * PICTURE.0 as i32 + x) * 4 + 1) as usize]) / 255.0).powf(2.2);
            around.map(light).sum::<f32>() / 81.0
        })
    };
    // (another test may have left hills that are still being taken away)
    while { bright(played, &fog(1.0, Fog::Visible, Fog::Visible)); !played.show.settled() } {}
    // (the first picture of a place is only roughly painted, and shadows far away are painted anew once in a while)
    for _ in 0..30 {
        bright(played, &fog(1.0, Fog::Visible, Fog::Visible));
    }
    let day = bright(played, &fog(1.0, Fog::Visible, Fog::Visible));
    assert!(day[0] > 0.05 && day[1] > 0.05, "{day:?}");
    // It gets dark little by little
    bright(played, &fog(2.0, Fog::Visible, Fog::Visible));
    bright(played, &fog(2.01, Fog::Unseen, Fog::Seen));
    let soon = bright(played, &fog(2.3, Fog::Unseen, Fog::Seen));
    let then = bright(played, &fog(4.0, Fog::Unseen, Fog::Seen));
    assert!(soon[0] < day[0] * 0.8 && soon[0] > day[0] * 0.05, "{day:?} {soon:?}");
    assert!(then[0] < 0.002, "{day:?} {then:?}");
    assert!((0.15..0.4).contains(&(then[1] / day[1])), "{day:?} {then:?}");
    bright(played, &fog(5.0, Fog::Visible, Fog::Visible));
    let again = bright(played, &fog(7.0, Fog::Visible, Fog::Visible));
    assert!((0..2).all(|i| (again[i] / day[i] - 1.0).abs() < 0.15), "{day:?} {again:?}");
}

#[test]
fn hills_that_nobody_knows_do_not_show_themselves() {
    played!(played);
    let mut high = |time, fog| {
        let mut scene = hills(time);
        scene.land.fog.fill(Fog::Unseen);
        for x in 0..4 {
            let i = scene.land.index(x, 9);
            scene.land.fog[i] = Fog::Visible;
        }
        let i = scene.land.index(12, 9);
        scene.land.fog[i] = fog;
        played.tell(&scene);
        // Its top, beside it, far away, and next to what is known
        [(12, 9), (13, 9), (20, 20), (1, 10)].map(|(x, y)| {
            let [x, z] = played.place(x, y);
            played.show.ground().height(x, z)
        })
    };
    let flat = high(1.0, Fog::Unseen);
    // (the height between the nodes is rounded a little differently from place to place)
    let same = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(same(flat[0], flat[1]) && same(flat[1], flat[2]) && !same(flat[3], flat[0]), "{flat:?}");
    let known = high(2.0, Fog::Visible);
    assert!(known[0] > flat[0] + 1.0 && known[1] > flat[1] + 1.0 && known[2] == flat[2], "{flat:?} {known:?}");
    assert_eq!(high(3.0, Fog::Seen), known, "one remembers them");
}

#[test]
fn a_house_takes_its_shadow_with_it() {
    let Some(mut there) = played() else { return };
    let (gpu, played) = there.as_mut().expect("it is there");
    let [x, z] = played.place(10, 10);
    let view = Eye { place: [x, 60.0, z], turn: 0.0, tilt: -1.55, angle: 0.8 }.view(1.5);
    let mut seen = |things: Vec<Thing>| {
        // (long after what was there before has fallen)
        played.tell(&at(1000.0, things.clone()));
        played.tell(&at(1.0, things));
        let own = |played: &mut Played| wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| played.draw(gpu, target, (w, h), &view)).expect("a picture");
        // (grass has to grow, and another test may have left hills that are still being taken away)
        while { own(played); !played.show.settled() } {}
        // (shadows far away are painted anew once in a while)
        for _ in 0..30 {
            own(played);
        }
        own(played)
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    let before = seen(Vec::new());
    let house = seen(vec![thing(10, 10, What::Building(BuildingInfo::new(Building::Headquarters, Nation::Romans)))]);
    assert!(differ(&before, &house) > 5000);
    assert_eq!(differ(&before, &seen(Vec::new())), 0);
}

#[test]
fn a_picture_is_the_same_in_somebody_elses_pass() {
    let Some(mut there) = played() else { return };
    let (gpu, played) = there.as_mut().expect("it is there");
    played.tell(&hills(1.0));
    let view = views(played, 10, 10).swap_remove(0);
    let own = |played: &mut Played| wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| played.draw(gpu, target, (w, h), &view)).expect("a picture");
    while { own(played); !played.show.settled() } {}
    // (shadows far away are painted anew once in a while)
    for _ in 0..30 {
        own(played);
    }
    let one = own(played);
    let two = own(played);
    let differ: Vec<_> = (0..one.len()).filter(|i| one[*i] != two[*i]).collect();
    let most = differ.iter().map(|i| one[*i].abs_diff(two[*i])).max();
    assert!(differ.is_empty(), "it stays as it is: {} bytes, {most:?}, {:?}", differ.len(), differ.iter().take(9).map(|i| (i / 4 % 300, i / 1200)).collect::<Vec<_>>());
    let other = wusel_gpu::shot::pixels(gpu, FORMAT, PICTURE, |target, w, h| {
        played.prepare(gpu, (w, h), &view);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: Default::default() })],
            ..Default::default()
        });
        played.show.paint(&mut pass);
        drop(pass);
        gpu.queue.submit([encoder.finish()]);
    })
    .expect("a picture");
    assert!(one.iter().any(|b| *b != one[0]));
    assert!(one == other);
}
