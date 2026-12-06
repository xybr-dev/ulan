use std::collections::HashSet;

use laravel::time::Timestamp;
use serde::Serialize;

use crate::pagasa::{Advisory, Area, Product, Statement, Watch, Window, clock, local_date, serialize_local};
use crate::places::{Coordinates, Nearby, Places};

pub const DEFAULT_RADIUS_KM: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Rain is being experienced in the municipality the point is in.
    Raining,
    /// Rain is expected in the municipality the point is in.
    Imminent,
    /// An advisory names a municipality near the point, but not the one it is in.
    Nearby,
    /// Only a Thunderstorm Watch applies.
    Watch,
    /// Nothing applies. This is not proof of dry weather.
    Clear,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    pub level: Level,
    pub summary: String,
    pub expected: Vec<Hit>,
    pub experienced: Vec<Hit>,
    pub watch: Option<WatchHit>,
    pub radius_km: f64,
    #[serde(serialize_with = "serialize_local")]
    pub as_of: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub psgc: String,
    pub name: String,
    pub province: String,
    pub distance_km: f64,
    pub window: Window,
    pub advisory: u32,
    #[serde(serialize_with = "serialize_local")]
    pub issued_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WatchHit {
    #[serde(serialize_with = "serialize_local")]
    pub issued_at: Timestamp,
    #[serde(serialize_with = "serialize_local")]
    pub until: Timestamp,
}

/// Works out what the current advisories and watches mean for a point.
pub fn assess(products: &[Product], point: Coordinates, radius_km: f64, now: Timestamp, places: &Places) -> Status {
    let nearby = places.nearby(point, radius_km);

    let (expected, experienced) = hits(products, &nearby, now);
    let watch = watch(products, &nearby, now);

    let level = level(&expected, &experienced, watch.is_some());
    let summary = summary(level, &expected, &experienced, watch.as_ref(), now);

    Status {
        level,
        summary,
        expected,
        experienced,
        watch,
        radius_km,
        as_of: now,
    }
}

/// For each nearby municipality, only the newest advisory that names it counts.
/// Each statement lapses on its own window, so a live statement never keeps a finished one alive.
fn hits(products: &[Product], nearby: &[Nearby<'_>], now: Timestamp) -> (Vec<Hit>, Vec<Hit>) {
    let mut advisories: Vec<&Advisory> = products
        .iter()
        .filter_map(|product| match product {
            Product::Advisory(advisory) => Some(advisory),
            Product::Watch(_) => None,
        })
        .collect();
    advisories.sort_by_key(|advisory| std::cmp::Reverse(advisory.issued_at));

    let mut settled = HashSet::new();
    let mut expected = Vec::new();
    let mut experienced = Vec::new();

    for advisory in advisories {
        let live = |window: Option<Window>| window.filter(|window| window.to > now);
        let experienced_window = live(advisory.experienced_window());
        let expected_window = live(advisory.expected_window());

        for near in nearby {
            if settled.contains(&near.municipality.psgc) {
                continue;
            }

            if let Some(window) = experienced_window
                && names(advisory.experienced.as_ref(), near)
            {
                settled.insert(near.municipality.psgc.clone());
                experienced.push(hit(advisory, near, window));
            } else if let Some(window) = expected_window
                && names(advisory.expected.as_ref(), near)
            {
                settled.insert(near.municipality.psgc.clone());
                expected.push(hit(advisory, near, window));
            }
        }
    }

    (expected, experienced)
}

fn names(statement: Option<&Statement>, near: &Nearby<'_>) -> bool {
    statement.is_some_and(|statement| statement.areas.iter().any(|area| is_named_by(near, area)))
}

fn is_named_by(near: &Nearby<'_>, area: &Area) -> bool {
    near.municipality.is_named_by(&area.province, &area.municipalities)
}

fn hit(advisory: &Advisory, near: &Nearby<'_>, window: Window) -> Hit {
    Hit {
        psgc: near.municipality.psgc.clone(),
        name: near.municipality.short_name().to_owned(),
        province: near.municipality.province.clone(),
        distance_km: (near.distance_km * 10.0).round() / 10.0,
        window,
        advisory: advisory.number,
        issued_at: advisory.issued_at,
    }
}

fn watch(products: &[Product], nearby: &[Nearby<'_>], now: Timestamp) -> Option<WatchHit> {
    products
        .iter()
        .filter_map(|product| match product {
            Product::Watch(watch) if watch.window().to > now => Some(watch),
            _ => None,
        })
        .filter(|watch| covers_any(watch, nearby))
        .max_by_key(|watch| watch.issued_at)
        .map(|watch| WatchHit {
            issued_at: watch.issued_at,
            until: watch.window().to,
        })
}

fn covers_any(watch: &Watch, nearby: &[Nearby<'_>]) -> bool {
    nearby
        .iter()
        .any(|near| watch.areas.iter().any(|area| is_named_by(near, area)))
}

fn level(expected: &[Hit], experienced: &[Hit], watch: bool) -> Level {
    let here = |hits: &[Hit]| hits.iter().any(|hit| hit.distance_km == 0.0);

    if here(experienced) {
        Level::Raining
    } else if here(expected) {
        Level::Imminent
    } else if !expected.is_empty() || !experienced.is_empty() {
        Level::Nearby
    } else if watch {
        Level::Watch
    } else {
        Level::Clear
    }
}

/// One short line that fits an iOS notification.
fn summary(level: Level, expected: &[Hit], experienced: &[Hit], watch: Option<&WatchHit>, now: Timestamp) -> String {
    let mut all: Vec<(&Hit, bool)> = experienced
        .iter()
        .map(|hit| (hit, true))
        .chain(expected.iter().map(|hit| (hit, false)))
        .collect();
    all.sort_by(|a, b| a.0.distance_km.total_cmp(&b.0.distance_km));

    let Some(&(lead, raining)) = all.first() else {
        return match watch {
            Some(watch) => format!(
                "Thunderstorms possible until {}. No advisory near you yet.",
                clock_on(watch.until, now)
            ),
            None => "No thunderstorm advisory near you. That doesn't guarantee dry weather.".to_owned(),
        };
    };

    let place = match level {
        Level::Raining | Level::Imminent => lead.name.clone(),
        _ => format!("{} ({} km away)", lead.name, lead.distance_km.round()),
    };

    let mut line = if raining {
        format!(
            "Rain now in {place}, may persist until {}.",
            clock_on(lead.window.to, now)
        )
    } else {
        format!("Rain expected in {place}, {}.", range(lead.window, now))
    };

    let others: Vec<String> = all[1..]
        .iter()
        .take(2)
        .map(|(hit, _)| format!("{} ({} km)", hit.name, hit.distance_km.round()))
        .collect();
    if !others.is_empty() {
        line.push_str(&format!(" Also nearby: {}.", others.join(", ")));
    }

    line
}

/// A clock time, with "tomorrow" or the date when it isn't today in Philippine time.
fn clock_on(timestamp: Timestamp, now: Timestamp) -> String {
    let (day, today) = (local_date(timestamp), local_date(now));

    if day == today {
        clock(timestamp)
    } else if today.tomorrow().is_ok_and(|tomorrow| tomorrow == day) {
        format!("{} tomorrow", clock(timestamp))
    } else {
        format!("{} on {}", clock(timestamp), day.strftime("%b %-d"))
    }
}

fn range(window: Window, now: Timestamp) -> String {
    format!("{} to {}", clock(window.from), clock_on(window.to, now))
}
