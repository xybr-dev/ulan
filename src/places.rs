use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

const EARTH_RADIUS_KM: f64 = 6371.0088;

static MUNICIPALITIES: &str = include_str!("../data/municipalities.json");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coordinates {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug)]
pub struct Municipality {
    pub psgc: String,
    pub province: String,
    pub name: String,
    pub centroid: Coordinates,
    key: String,
    polygons: Vec<Polygon>,
    bounds: Bounds,
}

#[derive(Debug, Clone, Copy)]
pub struct Nearby<'a> {
    pub municipality: &'a Municipality,
    pub distance_km: f64,
}

pub struct Places {
    municipalities: Vec<Municipality>,
    by_key: HashMap<String, usize>,
}

/// An outer ring followed by any holes, each as flat `lon, lat` pairs.
#[derive(Debug)]
struct Polygon(Vec<Vec<f64>>);

#[derive(Debug, Clone, Copy)]
struct Bounds {
    min_lon: f64,
    max_lon: f64,
    min_lat: f64,
    max_lat: f64,
}

#[derive(Deserialize)]
struct Record {
    psgc: String,
    province: String,
    name: String,
    key: String,
    lat: f64,
    lon: f64,
    polygons: Vec<Vec<Vec<f64>>>,
}

impl Places {
    pub fn get() -> &'static Places {
        static PLACES: OnceLock<Places> = OnceLock::new();

        PLACES.get_or_init(|| Places::from_json(MUNICIPALITIES).expect("data/municipalities.json is valid"))
    }

    pub fn from_json(json: &str) -> serde_json::Result<Places> {
        let records: Vec<Record> = serde_json::from_str(json)?;

        let mut municipalities = Vec::with_capacity(records.len());
        let mut by_key = HashMap::with_capacity(records.len());

        for record in records {
            by_key.insert(record.key.clone(), municipalities.len());

            let polygons: Vec<Polygon> = record.polygons.into_iter().map(Polygon).collect();
            let bounds = Bounds::of(&polygons);

            municipalities.push(Municipality {
                psgc: record.psgc,
                province: record.province,
                name: record.name,
                centroid: Coordinates {
                    lat: record.lat,
                    lon: record.lon,
                },
                key: record.key,
                polygons,
                bounds,
            });
        }

        Ok(Places { municipalities, by_key })
    }

    pub fn len(&self) -> usize {
        self.municipalities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.municipalities.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Municipality> {
        self.municipalities.iter()
    }

    /// Looks up a municipality by the names PAGASA uses, such as `SouthernLeyte` and `CityOfMaasin`.
    pub fn find(&self, province: &str, municipality: &str) -> Option<&Municipality> {
        self.by_key
            .get(&key(province, municipality))
            .map(|&index| &self.municipalities[index])
    }

    /// Every municipality whose boundary lies within `radius_km` of the point, nearest first.
    /// A point inside a municipality is at distance zero from it.
    pub fn nearby(&self, point: Coordinates, radius_km: f64) -> Vec<Nearby<'_>> {
        let mut nearby: Vec<Nearby> = self
            .municipalities
            .iter()
            .filter(|municipality| municipality.bounds.distance_km(point) <= radius_km)
            .filter_map(|municipality| {
                let distance_km = municipality.distance_km(point);

                (distance_km <= radius_km).then_some(Nearby {
                    municipality,
                    distance_km,
                })
            })
            .collect();

        nearby.sort_by(|a, b| a.distance_km.total_cmp(&b.distance_km));

        nearby
    }
}

impl Municipality {
    /// Whether a PAGASA area such as `#Leyte(Abuyog)` names this municipality; no municipalities means the whole province.
    pub fn is_named_by(&self, province: &str, municipalities: &[String]) -> bool {
        if !self.key.starts_with(&format!("{}|", normalize(province))) {
            return false;
        }

        municipalities.is_empty() || municipalities.iter().any(|name| self.key == key(province, name))
    }

    /// The name without a leading "City of", the way people say it.
    pub fn short_name(&self) -> &str {
        self.name.strip_prefix("City of ").unwrap_or(&self.name)
    }

    pub fn distance_km(&self, point: Coordinates) -> f64 {
        let project = Projection::around(point);

        let mut nearest = f64::INFINITY;
        for polygon in &self.polygons {
            if polygon.contains(point) {
                return 0.0;
            }

            nearest = nearest.min(polygon.edge_distance_km(&project));
        }

        nearest
    }
}

impl Polygon {
    fn contains(&self, point: Coordinates) -> bool {
        let (outer, holes) = self.0.split_first().expect("a polygon has an outer ring");

        ring_contains(outer, point) && !holes.iter().any(|hole| ring_contains(hole, point))
    }

    fn edge_distance_km(&self, project: &Projection) -> f64 {
        self.0
            .iter()
            .flat_map(|ring| ring.windows(4).step_by(2))
            .map(|edge| project.segment_distance_km([edge[0], edge[1]], [edge[2], edge[3]]))
            .fold(f64::INFINITY, f64::min)
    }
}

fn ring_contains(ring: &[f64], point: Coordinates) -> bool {
    let count = ring.len() / 2;
    let mut inside = false;

    let mut previous = count - 1;
    for current in 0..count {
        let (xi, yi) = (ring[2 * current], ring[2 * current + 1]);
        let (xj, yj) = (ring[2 * previous], ring[2 * previous + 1]);

        if (yi > point.lat) != (yj > point.lat) && point.lon < (xj - xi) * (point.lat - yi) / (yj - yi) + xi {
            inside = !inside;
        }

        previous = current;
    }

    inside
}

/// A flat projection centred on the query point, accurate to well under a percent at these distances.
struct Projection {
    origin: Coordinates,
    km_per_degree_lon: f64,
    km_per_degree_lat: f64,
}

impl Projection {
    fn around(origin: Coordinates) -> Self {
        let km_per_degree_lat = EARTH_RADIUS_KM.to_radians();

        Projection {
            origin,
            km_per_degree_lon: km_per_degree_lat * origin.lat.to_radians().cos(),
            km_per_degree_lat,
        }
    }

    fn to_km(&self, [lon, lat]: [f64; 2]) -> [f64; 2] {
        [
            (lon - self.origin.lon) * self.km_per_degree_lon,
            (lat - self.origin.lat) * self.km_per_degree_lat,
        ]
    }

    fn segment_distance_km(&self, a: [f64; 2], b: [f64; 2]) -> f64 {
        let [ax, ay] = self.to_km(a);
        let [bx, by] = self.to_km(b);
        let (dx, dy) = (bx - ax, by - ay);

        let length_squared = dx * dx + dy * dy;
        let along = if length_squared == 0.0 {
            0.0
        } else {
            (-(ax * dx + ay * dy) / length_squared).clamp(0.0, 1.0)
        };

        (ax + along * dx).hypot(ay + along * dy)
    }
}

impl Bounds {
    fn of(polygons: &[Polygon]) -> Self {
        let mut bounds = Bounds {
            min_lon: f64::INFINITY,
            max_lon: f64::NEG_INFINITY,
            min_lat: f64::INFINITY,
            max_lat: f64::NEG_INFINITY,
        };

        for pair in polygons
            .iter()
            .flat_map(|polygon| &polygon.0)
            .flat_map(|ring| ring.chunks(2))
        {
            bounds.min_lon = bounds.min_lon.min(pair[0]);
            bounds.max_lon = bounds.max_lon.max(pair[0]);
            bounds.min_lat = bounds.min_lat.min(pair[1]);
            bounds.max_lat = bounds.max_lat.max(pair[1]);
        }

        bounds
    }

    /// A lower bound on the distance to anything inside the box, so it can rule municipalities out cheaply.
    fn distance_km(&self, point: Coordinates) -> f64 {
        let project = Projection::around(point);

        let dlon = (self.min_lon - point.lon).max(point.lon - self.max_lon).max(0.0) * project.km_per_degree_lon;
        let dlat = (self.min_lat - point.lat).max(point.lat - self.max_lat).max(0.0) * project.km_per_degree_lat;

        dlon.hypot(dlat)
    }
}

/// The lookup key for a province and municipality: lowercase letters and digits only, without accents,
/// a leading "City of" or a trailing "City", so `CityOfMaasin` and `City of Maasin` both give `maasin`.
pub fn key(province: &str, municipality: &str) -> String {
    format!("{}|{}", normalize(province), normalize(municipality))
}

fn normalize(name: &str) -> String {
    let letters: String = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(strip_accent)
        .filter(char::is_ascii_alphanumeric)
        .collect();

    let letters = letters.strip_prefix("cityof").unwrap_or(&letters);

    letters.strip_suffix("city").unwrap_or(letters).to_owned()
}

fn strip_accent(letter: char) -> char {
    match letter {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        other => other,
    }
}
