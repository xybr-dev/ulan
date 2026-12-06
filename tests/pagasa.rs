use app::pagasa::{self, Advisory, Area, Error, Product, Watch};
use laravel::time::{SignedDuration, Timestamp};

const LIVE: &str = include_str!("fixtures/visprsd-2026-12-06.html");

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

fn minutes(count: i64) -> SignedDuration {
    SignedDuration::from_mins(count)
}

fn area(province: &str, municipalities: &[&str]) -> Area {
    Area {
        province: province.to_owned(),
        municipalities: municipalities.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn advisory(product: &Product) -> &Advisory {
    match product {
        Product::Advisory(advisory) => advisory,
        Product::Watch(_) => panic!("expected an advisory"),
    }
}

fn watch(product: &Product) -> &Watch {
    match product {
        Product::Watch(watch) => watch,
        Product::Advisory(_) => panic!("expected a watch"),
    }
}

#[test]
fn it_reads_every_product_on_the_live_page_newest_first() {
    let products = pagasa::parse_page(LIVE).unwrap();

    assert_eq!(products.len(), 3);
    assert_eq!(advisory(&products[0]).number, 7);
    assert_eq!(advisory(&products[1]).number, 6);
    watch(&products[2]);
}

#[test]
fn it_reads_the_issue_time_as_philippine_time() {
    let products = pagasa::parse_page(LIVE).unwrap();

    assert_eq!(advisory(&products[0]).issued_at, at("2026-12-06T05:52:00Z"));
    assert_eq!(advisory(&products[1]).issued_at, at("2026-12-06T05:16:00Z"));
    assert_eq!(watch(&products[2]).issued_at, at("2026-12-06T02:00:00Z"));
}

#[test]
fn it_separates_expected_from_experienced_areas() {
    let products = pagasa::parse_page(LIVE).unwrap();
    let advisory = advisory(&products[0]);

    let expected = advisory.expected.as_ref().unwrap();
    assert_eq!(expected.areas[0], area("Leyte", &["Abuyog"]));
    assert_eq!(
        expected.areas[1],
        area(
            "SouthernLeyte",
            &[
                "CityOfMaasin",
                "Malitbog",
                "Liloan",
                "SanFrancisco",
                "SanJuan",
                "Hinundayan",
                "Anahawan",
                "Hinunangan",
                "SaintBernard",
                "Libagon",
            ],
        ),
    );

    let experienced = advisory.experienced.as_ref().unwrap();
    assert_eq!(experienced.areas[0], area("Leyte", &["Bato", "Hilongos"]));
    assert_eq!(experienced.areas.len(), 4);
}

#[test]
fn it_splits_municipalities_written_with_and() {
    let products = pagasa::parse_page(LIVE).unwrap();
    let expected = advisory(&products[0]).expected.as_ref().unwrap();
    let palawan = expected.areas.iter().find(|area| area.province == "Palawan").unwrap();

    assert_eq!(
        palawan.municipalities,
        ["Taytay", "ElNido", "Roxas", "Balabac", "Bataraza"]
    );
}

#[test]
fn it_keeps_accented_municipality_names() {
    let products = pagasa::parse_page(LIVE).unwrap();
    let experienced = advisory(&products[1]).experienced.as_ref().unwrap();
    let iloilo = experienced.areas.iter().find(|area| area.province == "Iloilo").unwrap();

    assert_eq!(iloilo.municipalities, ["CityOfPassi", "Dueñas", "Oton"]);
}

#[test]
fn it_reads_the_durations_in_the_text() {
    let products = pagasa::parse_page(LIVE).unwrap();
    let advisory = advisory(&products[0]);

    let expected = advisory.expected.as_ref().unwrap().horizon;
    assert_eq!((expected.min, expected.max), (minutes(30), minutes(60)));

    let experienced = advisory.experienced.as_ref().unwrap().horizon;
    assert_eq!((experienced.min, experienced.max), (minutes(60), minutes(120)));

    let watch = watch(&products[2]).horizon;
    assert_eq!((watch.min, watch.max), (minutes(720), minutes(720)));
}

#[test]
fn it_derives_the_windows_from_the_issue_time() {
    let products = pagasa::parse_page(LIVE).unwrap();
    let advisory = advisory(&products[0]);

    let arrival = advisory.expected_window().unwrap();
    assert_eq!(
        (arrival.from, arrival.to),
        (at("2026-12-06T06:22:00Z"), at("2026-12-06T06:52:00Z"))
    );

    let ongoing = advisory.experienced_window().unwrap();
    assert_eq!(
        (ongoing.from, ongoing.to),
        (at("2026-12-06T05:52:00Z"), at("2026-12-06T07:52:00Z"))
    );

    let watch = watch(&products[2]).window();
    assert_eq!(
        (watch.from, watch.to),
        (at("2026-12-06T02:00:00Z"), at("2026-12-06T14:00:00Z"))
    );
}

#[test]
fn it_reads_a_watch_as_whole_provinces() {
    let products = pagasa::parse_page(LIVE).unwrap();
    let watch = watch(&products[2]);

    assert_eq!(watch.areas.len(), 17);
    assert!(watch.areas.iter().all(Area::is_whole_province));
    assert_eq!(watch.areas[0].province, "Cebu");
    assert_eq!(watch.areas[16].province, "OccidentalMindoro");
    assert!(watch.areas.iter().any(|area| area.province == "SouthernLeyte"));
}

#[test]
fn it_reports_a_quiet_page_as_no_products() {
    let html = r#"<div id="thunderstorms" class="tab-pane fade in">
        </div>
        <div id="special-forecasts" class="tab-pane fade in"></div>"#;

    assert_eq!(pagasa::parse_page(html), Ok(Vec::new()));
}

#[test]
fn it_fails_loudly_when_the_section_is_gone() {
    assert_eq!(
        pagasa::parse_page("<html><body>Redesigned</body></html>"),
        Err(Error::SectionNotFound)
    );
}

#[test]
fn it_fails_loudly_on_an_unreadable_issue_time() {
    let html = r#"<div id="thunderstorms" class="tab-pane"><div>Thunderstorm Watch #VISPRSD<br />
Issued at around noon<br />
<br />
Thunderstorm is MORE LIKELY to develop over #Leyte within 12 hours.</div></div>"#;

    assert!(matches!(pagasa::parse_page(html), Err(Error::IssueTime(_))));
}

#[test]
fn it_fails_loudly_on_an_advisory_without_a_forecast() {
    let html = r#"<div id="thunderstorms" class="tab-pane"><div>Thunderstorm Advisory No. 9  #VISPRSD<br />
Issued at 02:00 PM 06 December 2026<br />
<br />
Something PAGASA worded differently.</div></div>"#;

    assert!(matches!(pagasa::parse_page(html), Err(Error::Forecast(_))));
}

#[test]
fn it_accepts_a_bare_province_in_an_advisory() {
    let html = r#"<div id="thunderstorms" class="tab-pane"><div>Thunderstorm Advisory No. 1  #VISPRSD<br />
Issued at 09:05 AM 07 December 2026<br />
<br />
Moderate to Heavy rainshowers are expected over #Biliran, #Leyte(Palo) within the next 30 minutes to an hour.</div></div>"#;

    let products = pagasa::parse_page(html).unwrap();
    let expected = advisory(&products[0]).expected.as_ref().unwrap();

    assert!(expected.areas[0].is_whole_province());
    assert_eq!(expected.areas[1], area("Leyte", &["Palo"]));
    assert!(advisory(&products[0]).experienced.is_none());
}
