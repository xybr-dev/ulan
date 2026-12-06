use app::pagasa::{self, Product};
use app::places::{Coordinates, Places};
use app::status::{self, Level, Status};
use laravel::time::Timestamp;

const LIVE: &str = include_str!("fixtures/visprsd-2026-12-06.html");

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

fn centroid(province: &str, municipality: &str) -> Coordinates {
    Places::get().find(province, municipality).unwrap().centroid
}

fn assess(products: &[Product], point: Coordinates, now: &str) -> Status {
    status::assess(products, point, status::DEFAULT_RADIUS_KM, at(now), Places::get())
}

fn live() -> Vec<Product> {
    pagasa::parse_page(LIVE).unwrap()
}

fn page(body: &str) -> Vec<Product> {
    pagasa::parse_page(&format!(r#"<div id="thunderstorms" class="tab-pane">{body}</div>"#)).unwrap()
}

fn names(hits: &[status::Hit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.name.as_str()).collect()
}

// 2:00 PM in the Philippines, eight minutes after Advisory No. 7 was issued.
const AFTERNOON: &str = "2026-12-06T06:00:00Z";

#[test]
fn it_reports_imminent_rain_in_the_municipality_you_are_in() {
    let status = assess(&live(), centroid("Leyte", "Abuyog"), AFTERNOON);

    assert_eq!(status.level, Level::Imminent);
    assert_eq!(names(&status.expected)[0], "Abuyog");
    assert_eq!(status.expected[0].distance_km, 0.0);
    assert_eq!(status.expected[0].advisory, 7);
    assert_eq!(status.expected[0].window.from, at("2026-12-06T06:22:00Z"));
    assert_eq!(status.expected[0].window.to, at("2026-12-06T06:52:00Z"));
    assert!(
        status
            .summary
            .starts_with("Rain expected in Abuyog, 2:22 PM to 2:52 PM."),
        "{}",
        status.summary
    );
}

#[test]
fn it_reports_rain_already_falling_where_you_are() {
    let status = assess(&live(), centroid("Leyte", "Hilongos"), AFTERNOON);

    assert_eq!(status.level, Level::Raining);
    assert_eq!(names(&status.experienced)[0], "Hilongos");
    assert_eq!(status.experienced[0].window.to, at("2026-12-06T07:52:00Z"));
    assert!(
        status
            .summary
            .starts_with("Rain now in Hilongos, may persist until 3:52 PM."),
        "{}",
        status.summary
    );
}

#[test]
fn it_reports_rain_in_a_neighbouring_municipality_as_nearby() {
    let border = Coordinates {
        lat: 10.5487,
        lon: 124.79707,
    };

    let status = assess(&live(), border, AFTERNOON);

    assert_eq!(status.level, Level::Nearby);
    assert_eq!(names(&status.experienced), ["Hilongos"]);
    assert_eq!(status.experienced[0].distance_km, 9.0);
    assert!(status.expected.is_empty());
    assert_eq!(
        status.summary,
        "Rain now in Hilongos (9 km away), may persist until 3:52 PM."
    );
}

#[test]
fn it_attaches_the_watch_that_covers_the_area() {
    let status = assess(&live(), centroid("Leyte", "Hilongos"), AFTERNOON);

    let watch = status.watch.unwrap();
    assert_eq!(watch.issued_at, at("2026-12-06T02:00:00Z"));
    assert_eq!(watch.until, at("2026-12-06T14:00:00Z"));
}

#[test]
fn it_drops_an_advisory_once_its_two_hours_are_up() {
    let status = assess(&live(), centroid("Leyte", "Hilongos"), "2026-12-06T08:30:00Z");

    assert_eq!(status.level, Level::Watch);
    assert!(status.experienced.is_empty());
    assert_eq!(
        status.summary,
        "Thunderstorms possible until 10:00 PM. No advisory near you yet."
    );
}

#[test]
fn it_drops_an_expected_window_that_has_passed_while_the_rest_of_the_advisory_is_still_live() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 9  #VISPRSD<br />
Issued at 07:34 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Leyte(Hindang) within the next 30 minutes to an hour.<br />
<br />
The above conditions are being experienced in #Leyte(Hilongos) which may persist within 1 to 2 hours and may affect nearby areas.</div>"#,
    );
    let border = Coordinates {
        lat: 10.5487,
        lon: 124.79707,
    };

    // 8:53 PM, after Hindang's 8:04 PM to 8:34 PM window but within Hilongos' two hours.
    let status = assess(&products, border, "2026-12-06T12:53:00Z");

    assert!(status.expected.is_empty(), "{:?}", status.expected);
    assert_eq!(names(&status.experienced), ["Hilongos"]);
    assert_eq!(status.level, Level::Nearby);
}

#[test]
fn it_reports_clear_once_the_watch_has_also_expired() {
    let status = assess(&live(), centroid("Leyte", "Hilongos"), "2026-12-06T15:00:00Z");

    assert_eq!(status.level, Level::Clear);
    assert!(status.watch.is_none());
    assert_eq!(
        status.summary,
        "No thunderstorm advisory near you. That doesn't guarantee dry weather."
    );
}

#[test]
fn it_reports_clear_far_from_any_advisory() {
    let far = Coordinates { lat: 9.0, lon: 125.5 };

    assert_eq!(assess(&live(), far, AFTERNOON).level, Level::Clear);
}

#[test]
fn it_ignores_an_advisory_that_only_names_provinces_the_table_does_not_cover() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 5  #VISPRSD<br />
Issued at 02:00 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Bohol(Ubay, Mabini), #Palawan(ElNido) within the next 30 minutes to an hour.</div>"#,
    );

    let status = assess(&products, centroid("Leyte", "Baybay"), "2026-12-06T06:10:00Z");

    assert_eq!(status.level, Level::Clear);
    assert!(status.expected.is_empty());
}

#[test]
fn it_lets_the_newest_advisory_decide_for_each_municipality() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 2  #VISPRSD<br />
Issued at 02:30 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Leyte(Hilongos) within the next 30 minutes to an hour.</div>
<div>Thunderstorm Advisory No. 1  #VISPRSD<br />
Issued at 02:00 PM 06 December 2026<br />
<br />
The above conditions are being experienced in #Leyte(Hilongos) which may persist within 1 to 2 hours and may affect nearby areas.</div>"#,
    );

    let status = assess(&products, centroid("Leyte", "Hilongos"), "2026-12-06T06:40:00Z");

    assert_eq!(status.level, Level::Imminent);
    assert_eq!(names(&status.expected), ["Hilongos"]);
    assert_eq!(status.expected[0].advisory, 2);
    assert!(status.experienced.is_empty());
}

#[test]
fn it_applies_a_whole_province_advisory_to_every_nearby_municipality_in_it() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 3  #VISPRSD<br />
Issued at 02:00 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Leyte within the next 30 minutes to an hour.</div>"#,
    );

    let status = assess(&products, centroid("Leyte", "Baybay"), "2026-12-06T06:10:00Z");

    assert_eq!(status.level, Level::Imminent);
    assert_eq!(names(&status.expected)[0], "Baybay");
    assert!(status.expected.len() >= 3);
    assert!(status.expected.iter().all(|hit| hit.province == "Leyte"));
}

#[test]
fn it_lists_the_other_nearby_municipalities_after_the_lead() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 4  #VISPRSD<br />
Issued at 02:00 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Leyte(Hindang, Hilongos) within the next 30 minutes to an hour.</div>"#,
    );
    let border = Coordinates {
        lat: 10.5487,
        lon: 124.79707,
    };

    let status = assess(&products, border, "2026-12-06T06:10:00Z");

    assert_eq!(status.level, Level::Nearby);
    assert_eq!(
        status.summary,
        "Rain expected in Hindang (8 km away), 2:30 PM to 3:00 PM. Also nearby: Hilongos (9 km)."
    );
}

#[test]
fn it_serializes_for_the_shortcut() {
    let border = Coordinates {
        lat: 10.5487,
        lon: 124.79707,
    };

    let json = serde_json::to_value(assess(&live(), border, AFTERNOON)).unwrap();

    assert_eq!(json["level"], "nearby");
    assert_eq!(json["as_of"], "2026-12-06T14:00:00+08:00");
    assert_eq!(json["experienced"][0]["name"], "Hilongos");
    assert_eq!(json["experienced"][0]["window"]["to"], "2026-12-06T15:52:00+08:00");
    assert_eq!(json["experienced"][0]["issued_at"], "2026-12-06T13:52:00+08:00");
    assert_eq!(json["watch"]["until"], "2026-12-06T22:00:00+08:00");
}

#[test]
fn it_drops_fractions_of_a_second_from_the_json() {
    let border = Coordinates {
        lat: 10.5487,
        lon: 124.79707,
    };
    let now = at("2026-12-06T06:00:00.987654321Z");

    let status = status::assess(&live(), border, status::DEFAULT_RADIUS_KM, now, Places::get());

    assert_eq!(
        serde_json::to_value(status).unwrap()["as_of"],
        "2026-12-06T14:00:00+08:00"
    );
}

#[test]
fn it_says_tomorrow_when_a_watch_runs_past_midnight() {
    let products = page(
        r#"<div>Thunderstorm Watch #VISPRSD<br />
Issued at 11:00 PM 06 December 2026<br />
<br />
Thunderstorm is MORE LIKELY to develop over #Leyte within 12 hours.</div>"#,
    );

    let status = assess(&products, centroid("Leyte", "Hilongos"), "2026-12-06T15:30:00Z");

    assert_eq!(status.level, Level::Watch);
    assert_eq!(
        status.summary,
        "Thunderstorms possible until 11:00 AM tomorrow. No advisory near you yet."
    );
}

#[test]
fn it_says_tomorrow_when_the_expected_window_crosses_midnight() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 6  #VISPRSD<br />
Issued at 11:40 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Leyte(Hilongos) within the next 30 minutes to an hour.</div>"#,
    );

    let status = assess(&products, centroid("Leyte", "Hilongos"), "2026-12-06T15:45:00Z");

    assert_eq!(
        status.summary,
        "Rain expected in Hilongos, 12:10 AM to 12:40 AM tomorrow."
    );
}

#[test]
fn it_names_the_day_only_on_the_end_of_a_range_that_spans_midnight() {
    let products = page(
        r#"<div>Thunderstorm Advisory No. 6  #VISPRSD<br />
Issued at 11:10 PM 06 December 2026<br />
<br />
Rainshowers are expected over #Leyte(Hilongos) within the next 30 minutes to an hour.</div>"#,
    );

    let status = assess(&products, centroid("Leyte", "Hilongos"), "2026-12-06T15:15:00Z");

    assert_eq!(
        status.summary,
        "Rain expected in Hilongos, 11:40 PM to 12:10 AM tomorrow."
    );
}
