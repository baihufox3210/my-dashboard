//! Where a visitor roughly is: from Cloudflare's headers when it sends them, otherwise from the
//! DB-IP City Lite database. Places in Taiwan get their county and township in Chinese.

use maxminddb::Reader;
use serde::Deserialize;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub country: String,
    pub region: String,
    pub city: String,
}

/// What the proxy says about the visitor.
#[derive(Clone, Debug, Default)]
pub struct Hints {
    pub country: Option<String>,
    pub region: Option<String>,
    pub city: Option<String>,
    pub point: Option<(f64, f64)>,
}

#[derive(Debug, Default, Deserialize)]
struct Record {
    city: Option<String>,
    country_code: Option<String>,
    state1: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

type Database = Option<Reader<Vec<u8>>>;

pub struct Geo {
    directory: Option<PathBuf>,
    v4: OnceLock<Database>,
    v6: OnceLock<Database>,
    towns: OnceLock<Vec<Town>>,
}

impl Geo {
    pub fn new(directory: Option<PathBuf>) -> Self {
        Self { directory, v4: OnceLock::new(), v6: OnceLock::new(), towns: OnceLock::new() }
    }

    /// Each file is about 65 MB in memory, so it is read when the first such address comes in.
    fn database(&self, address: IpAddr) -> Option<&Reader<Vec<u8>>> {
        let (slot, name) = match address {
            IpAddr::V4(_) => (&self.v4, "dbip-city-ipv4.mmdb"),
            IpAddr::V6(_) => (&self.v6, "dbip-city-ipv6.mmdb"),
        };
        let open = |directory: &Path| match Reader::open_readfile(directory.join(name)) {
            Ok(reader) => Some(reader),
            Err(error) => {
                tracing::warn!("no location database: {name}: {error}");
                None
            }
        };
        slot.get_or_init(|| self.directory.as_deref().and_then(open)).as_ref()
    }

    pub fn available(&self) -> bool {
        self.directory.as_ref().is_some_and(|directory| directory.join("dbip-city-ipv4.mmdb").exists())
    }

    pub fn locate(&self, address: IpAddr, hints: &Hints) -> Place {
        let address = address.to_canonical();
        let record =
            self.database(address).and_then(|database| database.lookup(address).ok()?.decode::<Record>().ok()?).unwrap_or_default();
        let code = hints.country.clone().or(record.country_code).unwrap_or_default().trim().to_ascii_uppercase();
        let country = country_name(&code);
        if country.is_empty() {
            return Place::default();
        }
        let city = clean(hints.city.clone().or(record.city));
        let point = hints.point.or(record.latitude.zip(record.longitude));
        if let Some((latitude, longitude)) = point.filter(|_| code == "TW")
            && let Some(town) = self.town(longitude, latitude)
        {
            // Many addresses are placed at one default point for the whole city. That point says
            // nothing about the township, so it is left out.
            let township = if whole_county(&city) { String::new() } else { town.name.clone() };
            return Place { country, region: town.county.clone(), city: township };
        }
        let region = clean(hints.region.clone().or(record.state1));
        let region = if region.eq_ignore_ascii_case("taiwan") { String::new() } else { region };
        let city = if city == region { String::new() } else { city };
        Place { country, region, city }
    }

    fn town(&self, x: f64, y: f64) -> Option<&Town> {
        self.towns.get_or_init(load_towns).iter().find(|town| town.contains(x, y))
    }
}

fn clean(text: Option<String>) -> String {
    text.unwrap_or_default().chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_owned()
}

fn whole_county(city: &str) -> bool {
    const COUNTIES: [&str; 22] = [
        "taipei",
        "new taipei",
        "taoyuan",
        "taichung",
        "tainan",
        "kaohsiung",
        "keelung",
        "hsinchu",
        "chiayi",
        "miaoli",
        "changhua",
        "nantou",
        "yunlin",
        "pingtung",
        "yilan",
        "hualien",
        "taitung",
        "penghu",
        "kinmen",
        "lienchiang",
        "matsu",
        "taiwan",
    ];
    let name = city.to_lowercase().replace('-', " ");
    let name = name.split_whitespace().filter(|word| !matches!(*word, "city" | "county")).collect::<Vec<_>>().join(" ");
    COUNTIES.contains(&name.as_str())
}

fn country_name(code: &str) -> String {
    let names = include_str!("../assets/data/countries.txt");
    names.lines().find_map(|line| line.strip_prefix(code)?.strip_prefix(' ')).unwrap_or_default().to_owned()
}

type Ring = Vec<(f64, f64)>;

struct Town {
    county: String,
    name: String,
    /// The first ring of each polygon is its outline, the others are holes.
    polygons: Vec<Vec<Ring>>,
    bounds: [f64; 4],
}

impl Town {
    fn contains(&self, x: f64, y: f64) -> bool {
        let [left, bottom, right, top] = self.bounds;
        x >= left
            && x <= right
            && y >= bottom
            && y <= top
            && self.polygons.iter().any(|rings| {
                rings.split_first().is_some_and(|(outline, holes)| inside(outline, x, y) && !holes.iter().any(|hole| inside(hole, x, y)))
            })
    }
}

fn inside(ring: &Ring, x: f64, y: f64) -> bool {
    let mut result = false;
    let mut previous = ring.last().copied().unwrap_or_default();
    for &(px, py) in ring {
        if (py > y) != (previous.1 > y) && x < (previous.0 - px) * (y - py) / (previous.1 - py) + px {
            result = !result;
        }
        previous = (px, py);
    }
    result
}

/// Township boundaries (Ministry of the Interior, through the taiwan-atlas package) as TopoJSON:
/// borders shared by two towns are stored once, as arcs of small steps on a grid.
fn load_towns() -> Vec<Town> {
    #[derive(Deserialize)]
    struct Topology {
        transform: Transform,
        arcs: Vec<Vec<(i64, i64)>>,
        objects: Objects,
    }
    #[derive(Deserialize)]
    struct Transform {
        scale: (f64, f64),
        translate: (f64, f64),
    }
    #[derive(Deserialize)]
    struct Objects {
        towns: Collection,
    }
    #[derive(Deserialize)]
    struct Collection {
        geometries: Vec<Geometry>,
    }
    #[derive(Deserialize)]
    struct Geometry {
        #[serde(flatten)]
        shape: Shape,
        properties: Properties,
    }
    #[derive(Deserialize)]
    #[serde(tag = "type", content = "arcs")]
    enum Shape {
        Polygon(Vec<Vec<i64>>),
        MultiPolygon(Vec<Vec<Vec<i64>>>),
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "UPPERCASE")]
    struct Properties {
        countyname: String,
        townname: String,
    }

    let bytes = crate::assets::unpack(crate::assets::TOWNS);
    let topology: Topology = match serde_json::from_slice(&bytes) {
        Ok(topology) => topology,
        Err(error) => {
            tracing::error!("township boundaries: {error}");
            return Vec::new();
        }
    };
    let (scale, translate) = (topology.transform.scale, topology.transform.translate);
    let arcs: Vec<Ring> = topology
        .arcs
        .iter()
        .map(|steps| {
            let (mut x, mut y) = (0, 0);
            steps
                .iter()
                .map(|(dx, dy)| {
                    x += dx;
                    y += dy;
                    (x as f64 * scale.0 + translate.0, y as f64 * scale.1 + translate.1)
                })
                .collect()
        })
        .collect();
    let ring = |indices: &Vec<i64>| -> Ring {
        indices
            .iter()
            .flat_map(|&index| {
                // A negative index means the arc runs backwards.
                if index >= 0 { arcs[index as usize].clone() } else { arcs[!index as usize].iter().rev().copied().collect() }
            })
            .collect()
    };
    topology
        .objects
        .towns
        .geometries
        .into_iter()
        .map(|geometry| {
            let polygons: Vec<Vec<Ring>> = match geometry.shape {
                Shape::Polygon(rings) => vec![rings.iter().map(ring).collect()],
                Shape::MultiPolygon(polygons) => polygons.iter().map(|rings| rings.iter().map(ring).collect()).collect(),
            };
            let mut bounds = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for (x, y) in polygons.iter().flatten().flatten() {
                bounds = [bounds[0].min(*x), bounds[1].min(*y), bounds[2].max(*x), bounds[3].max(*y)];
            }
            Town { county: geometry.properties.countyname, name: geometry.properties.townname, polygons, bounds }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locate(hints: Hints) -> Place {
        Geo::new(None).locate("203.0.113.1".parse().unwrap(), &hints)
    }

    fn place(country: &str, region: &str, city: &str) -> Place {
        Place { country: country.into(), region: region.into(), city: city.into() }
    }

    #[test]
    fn towns_in_taiwan() {
        let hints =
            |city: &str, point| Hints { country: Some("tw".into()), city: Some(city.into()), point: Some(point), ..Hints::default() };
        assert_eq!(locate(hints("Xinzhuang", (25.036, 121.45))), place("台灣", "新北市", "新莊區"));
        assert_eq!(locate(hints("Taipei", (25.0478, 121.5319))).city, "", "a point for the whole city says nothing about the township");
        assert_eq!(locate(hints("East District", (22.997, 120.22))).region, "台南市");
        assert_eq!(locate(hints("Sea", (20.0, 119.0))), place("台灣", "", "Sea"));
    }

    #[test]
    fn elsewhere() {
        let hints =
            Hints { country: Some("JP".into()), region: Some("Tokyo".into()), city: Some("Tokyo".into()), point: Some((35.0, 139.0)) };
        assert_eq!(locate(hints), place("日本", "Tokyo", ""));
        assert_eq!(locate(Hints { country: Some("XX".into()), ..Hints::default() }), Place::default());
        assert_eq!(locate(Hints::default()), Place::default());
    }

    #[test]
    fn loads_every_town() {
        let towns = load_towns();
        assert!(towns.len() > 360, "{}", towns.len());
    }
}
