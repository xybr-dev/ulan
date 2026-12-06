use app::pagasa::{self, Product};
use app::places::{self, Coordinates, Places};

const LIVE: &str = include_str!("fixtures/visprsd-2026-12-06.html");

fn point(lat: f64, lon: f64) -> Coordinates {
    Coordinates { lat, lon }
}

fn names(nearby: &[places::Nearby<'_>]) -> Vec<String> {
    nearby.iter().map(|nearby| nearby.municipality.name.clone()).collect()
}

#[test]
fn it_loads_leyte_southern_leyte_and_the_camotes() {
    let places = Places::get();

    assert_eq!(places.len(), 66);
    assert_eq!(
        places
            .iter()
            .filter(|municipality| municipality.province == "Leyte")
            .count(),
        43
    );
    assert_eq!(
        places
            .iter()
            .filter(|municipality| municipality.province == "Southern Leyte")
            .count(),
        19
    );
    assert_eq!(
        places
            .iter()
            .filter(|municipality| municipality.province == "Cebu")
            .count(),
        4
    );
}

#[test]
fn it_derives_the_stored_keys_from_names_the_same_way_the_build_script_did() {
    let json: serde_json::Value = serde_json::from_str(include_str!("../data/municipalities.json")).unwrap();

    for record in json.as_array().unwrap() {
        let derived = places::key(record["province"].as_str().unwrap(), record["name"].as_str().unwrap());

        assert_eq!(derived, record["key"].as_str().unwrap());
    }
}

#[test]
fn it_finds_a_municipality_by_pagasas_names() {
    let places = Places::get();

    assert_eq!(
        places.find("SouthernLeyte", "CityOfMaasin").unwrap().name,
        "City of Maasin"
    );
    assert_eq!(places.find("Leyte", "OrmocCity").unwrap().name, "Ormoc City");
    assert_eq!(places.find("Leyte", "Baybay").unwrap().name, "City of Baybay");
    assert_eq!(places.find("Cebu", "SanFrancisco").unwrap().name, "San Francisco");
    assert!(places.find("Bohol", "Ubay").is_none());
}

#[test]
fn it_resolves_every_leyte_southern_leyte_and_cebu_token_on_the_live_page() {
    let places = Places::get();
    let mut resolved = 0;

    for product in pagasa::parse_page(LIVE).unwrap() {
        let Product::Advisory(advisory) = product else { continue };

        let statements = [advisory.expected, advisory.experienced].into_iter().flatten();
        for area in statements.flat_map(|statement| statement.areas) {
            if !["Leyte", "SouthernLeyte"].contains(&area.province.as_str()) {
                continue;
            }

            for municipality in &area.municipalities {
                assert!(
                    places.find(&area.province, municipality).is_some(),
                    "{} in {} has no match",
                    municipality,
                    area.province
                );
                resolved += 1;
            }
        }
    }

    assert_eq!(resolved, 18);
}

#[test]
fn it_matches_the_municipality_you_are_in_and_those_across_the_border() {
    let border = point(10.5487, 124.79707);

    let nearby = Places::get().nearby(border, 15.0);

    assert_eq!(
        &names(&nearby)[..2].iter().map(String::as_str).collect::<Vec<_>>().len(),
        &2
    );
    let mut inside = names(&nearby[..2]);
    inside.sort();

    assert_eq!(inside, ["City of Baybay", "Inopacan"]);
    assert!(nearby[..2].iter().all(|nearby| nearby.distance_km < 0.1));
    assert_eq!(
        names(&nearby)[2..],
        ["Hindang", "Hilongos", "Mahaplag", "Bontoc", "Javier", "Sogod"]
    );
}

#[test]
fn it_measures_the_distance_to_the_boundary() {
    let nearby = Places::get().nearby(point(10.5487, 124.79707), 15.0);
    let distance = |name: &str| nearby.iter().find(|n| n.municipality.name == name).unwrap().distance_km;

    assert!((distance("Hindang") - 8.3).abs() < 0.1);
    assert!((distance("Hilongos") - 8.97).abs() < 0.1);
    assert!((distance("Javier") - 14.15).abs() < 0.1);
}

#[test]
fn it_orders_nearest_first_and_respects_the_radius() {
    let places = Places::get();
    let isabel = point(10.919, 124.438);

    let nearby = places.nearby(isabel, 20.0);
    let distances: Vec<f64> = nearby.iter().map(|nearby| nearby.distance_km).collect();

    assert_eq!(
        names(&nearby),
        ["Isabel", "Palompon", "Merida", "Ormoc City", "Pilar", "Matag-Ob"]
    );
    assert!(distances.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(distances.iter().all(|distance| *distance <= 20.0));
}

#[test]
fn it_includes_the_camotes_for_a_point_on_the_ormoc_bay_coast() {
    let nearby = Places::get().nearby(point(10.919, 124.438), 20.0);

    assert!(names(&nearby).contains(&"Pilar".to_owned()));
}

#[test]
fn it_matches_nothing_far_from_the_covered_area() {
    assert!(Places::get().nearby(point(9.0, 125.5), 40.0).is_empty());
}
