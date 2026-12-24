// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Geofence shapes: circle, polygon and corridor along a line.

use anyhow::{Context as _, Result, bail};
use fleet_core::java;
use fleet_core::util::geo;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coordinate {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    shape: Shape,
    min: Coordinate,
    max: Coordinate,
}

#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Circle { center: Coordinate, radius: f64 },
    Polygon(Polygon),
    Polyline { points: Vec<Coordinate>, distance: f64 },
}

impl Geometry {
    /// Reads Traccar's well-known text, with the latitude first. `polyline_distance` is the half width of a line.
    pub fn parse(wkt: &str, polyline_distance: f64) -> Result<Self> {
        if wkt.starts_with("CIRCLE") {
            Self::circle(wkt)
        } else if wkt.starts_with("POLYGON") {
            let points = parse_points(between(wkt, "((", "))")?, 3)?;
            let (min, max) = boundary(&points, 0.0);
            Ok(Self { shape: Shape::Polygon(Polygon::new(points)), min, max })
        } else if wkt.starts_with("LINESTRING") {
            let points = parse_points(between(wkt, "(", ")")?, 2)?;
            let (min, max) = boundary(&points, polyline_distance);
            Ok(Self { shape: Shape::Polyline { points, distance: polyline_distance }, min, max })
        } else {
            bail!("Unknown geometry type")
        }
    }

    fn circle(wkt: &str) -> Result<Self> {
        let content = between(wkt, "(", ")")?;
        let parts = java::split(content, ",");
        let [center, radius] = parts[..] else { bail!("Not valid content") };
        let center = parse_point(center)?;
        let radius = java::parse_double(radius)?;
        // Traccar adds the radius in metres to degrees, which only makes the box larger than needed.
        let min = Coordinate { lat: center.lat - radius, lon: center.lon - radius };
        let max = Coordinate { lat: center.lat + radius, lon: center.lon + radius };
        Ok(Self { shape: Shape::Circle { center, radius }, min, max })
    }

    /// Whether a latitude and longitude range touches the bounding box.
    fn touches(&self, lat: (f64, f64), lon: (f64, f64)) -> bool {
        if self.min.lon >= 0.0 || self.max.lon < 0.0 {
            return !(lat.1 < self.min.lat || lat.0 > self.max.lat || lon.1 < self.min.lon || lon.0 > self.max.lon);
        }
        true
    }

    pub fn contains_point(&self, latitude: f64, longitude: f64) -> bool {
        if !self.touches((latitude, latitude), (longitude, longitude)) {
            return false;
        }
        match &self.shape {
            Shape::Circle { center, radius } => geo::distance(center.lat, center.lon, latitude, longitude) <= *radius,
            Shape::Polygon(polygon) => polygon.contains(latitude, longitude),
            Shape::Polyline { points, distance } => points.windows(2).any(|line| {
                let (start, end) = ((line[0].lat, line[0].lon), (line[1].lat, line[1].lon));
                geo::distance_to_line((latitude, longitude), start, end) <= *distance
            }),
        }
    }

    pub fn intersects_segment(&self, lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> bool {
        if !self.touches((lat1.min(lat2), lat1.max(lat2)), (lon1.min(lon2), lon1.max(lon2))) {
            return false;
        }
        let (from, to) = (Coordinate { lat: lat1, lon: lon1 }, Coordinate { lat: lat2, lon: lon2 });
        match &self.shape {
            Shape::Circle { center, radius } => {
                geo::distance_to_line((center.lat, center.lon), (lat1, lon1), (lat2, lon2)) <= *radius
            }
            Shape::Polygon(polygon) => {
                let closing = polygon.points.last().zip(polygon.points.first());
                closing.is_some_and(|(last, first)| segments_intersect(from, to, *last, *first))
                    || crosses_edges(&polygon.points, from, to)
                    || polygon.contains(lat1, lon1)
            }
            Shape::Polyline { points, .. } => crosses_edges(points, from, to),
        }
    }

    /// Java `toWkt()`.
    pub fn to_wkt(&self) -> String {
        let list = |points: &[Coordinate]| {
            let points = points.iter().map(|p| format!("{} {}", number(p.lat), number(p.lon)));
            points.collect::<Vec<_>>().join(", ")
        };
        match &self.shape {
            Shape::Circle { center, radius } => {
                format!("CIRCLE ({} {}, {})", number(center.lat), number(center.lon), one_decimal(*radius))
            }
            Shape::Polygon(polygon) => format!("POLYGON (({}))", list(&polygon.points)),
            Shape::Polyline { points, .. } => format!("LINESTRING ({})", list(points)),
        }
    }

    /// Square metres for a circle, square kilometres for a polygon and 0 for a line, as in Traccar.
    pub fn area(&self) -> f64 {
        match &self.shape {
            Shape::Circle { radius, .. } => std::f64::consts::PI * radius * radius,
            Shape::Polygon(polygon) => polygon.area(),
            Shape::Polyline { .. } => 0.0,
        }
    }
}

fn number(value: f64) -> String {
    java::double_to_string(value)
}

/// `DecimalFormat("0.#")`, which rounds halves to even.
fn one_decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}

fn between<'a>(wkt: &'a str, open: &str, close: &str) -> Result<&'a str> {
    let start = wkt.find(open).context("No content")? + open.len();
    let end = wkt.find(close).context("No content")?;
    let content = wkt.get(start..end).context("No content")?;
    if content.is_empty() {
        bail!("No content");
    }
    Ok(content)
}

fn parse_points(content: &str, minimum: usize) -> Result<Vec<Coordinate>> {
    let parts = java::split(content, ",");
    if parts.len() < minimum {
        bail!("Not valid content");
    }
    parts.into_iter().map(|part| parse_point(part.trim())).collect()
}

fn parse_point(text: &str) -> Result<Coordinate> {
    let mut tokens: Vec<&str> = text.split([' ', '\t', '\n', '\r', '\x0b', '\x0c']).collect();
    while tokens.len() > 1 && tokens.last().is_some_and(|token| token.is_empty()) {
        tokens.pop();
    }
    let [lat, lon] = tokens[..] else { bail!("Here must be two coordinates: {text}") };
    Ok(Coordinate { lat: java::parse_double(lat)?, lon: java::parse_double(lon)? })
}

fn boundary(points: &[Coordinate], padding: f64) -> (Coordinate, Coordinate) {
    let first = points.first().copied().unwrap_or(Coordinate { lat: 0.0, lon: 0.0 });
    let (mut min, mut max) = (first, first);
    for point in points {
        min = Coordinate { lat: min.lat.min(point.lat), lon: min.lon.min(point.lon) };
        max = Coordinate { lat: max.lat.max(point.lat), lon: max.lon.max(point.lon) };
    }
    if padding > 0.0 {
        let lat = geo::latitude_delta(padding);
        let lon = geo::longitude_delta(padding, min.lat).max(geo::longitude_delta(padding, max.lat));
        min = Coordinate { lat: min.lat - lat, lon: min.lon - lon };
        max = Coordinate { lat: max.lat + lat, lon: max.lon + lon };
    }
    (min, max)
}

/// A polygon with precomputed edges: `multiple * longitude + constant` is the latitude on edge `i`.
#[derive(Clone, Debug, PartialEq)]
struct Polygon {
    points: Vec<Coordinate>,
    constant: Vec<f64>,
    multiple: Vec<f64>,
    /// Set when the polygon crosses the 180th meridian.
    normalize: bool,
}

impl Polygon {
    fn new(points: Vec<Coordinate>) -> Self {
        let normalize = points.iter().any(|p| p.lon > 90.0) && points.iter().any(|p| p.lon < -90.0);
        let mut polygon = Self { points, constant: Vec::new(), multiple: Vec::new(), normalize };
        for i in 0..polygon.points.len() {
            let (previous, current) = polygon.edge(i);
            let (start, end) = (polygon.longitude(previous.lon), polygon.longitude(current.lon));
            if start == end {
                polygon.constant.push(current.lon);
                polygon.multiple.push(0.0);
            } else {
                polygon
                    .constant
                    .push(current.lat - (end * previous.lat) / (start - end) + (end * current.lat) / (start - end));
                polygon.multiple.push((previous.lat - current.lat) / (start - end));
            }
        }
        polygon
    }

    /// The edge that ends in point `i`.
    fn edge(&self, i: usize) -> (Coordinate, Coordinate) {
        (self.points[if i == 0 { self.points.len() - 1 } else { i - 1 }], self.points[i])
    }

    fn longitude(&self, longitude: f64) -> f64 {
        if self.normalize && longitude < -90.0 { longitude + 360.0 } else { longitude }
    }

    fn contains(&self, latitude: f64, longitude: f64) -> bool {
        let longitude = self.longitude(longitude);
        let mut inside = false;
        for i in 0..self.points.len() {
            let (previous, current) = self.edge(i);
            let (start, end) = (self.longitude(previous.lon), self.longitude(current.lon));
            if end < longitude && start >= longitude || start < longitude && end >= longitude {
                inside ^= longitude * self.multiple[i] + self.constant[i] < latitude;
            }
        }
        inside
    }

    /// Java asks Spatial4j, which takes the share of the bounding box that the shape fills in flat
    /// degrees and applies it to the area of that box on a sphere.
    fn area(&self) -> f64 {
        const DEG_TO_KM: f64 = 6371.0087714 * std::f64::consts::PI / 180.0;
        let (min, max) = boundary(&self.points, 0.0);
        let mut twice = 0.0;
        for i in 0..self.points.len() {
            let (previous, current) = self.edge(i);
            twice += previous.lon * current.lat - current.lon * previous.lat;
        }
        let flat = (max.lon - min.lon) * (max.lat - min.lat);
        if flat == 0.0 {
            return 0.0;
        }
        let height = max.lat.to_radians().sin() - min.lat.to_radians().sin();
        let sphere = height.to_degrees() * (max.lon - min.lon);
        (twice / 2.0).abs() / flat * sphere * DEG_TO_KM * DEG_TO_KM
    }
}

fn crosses_edges(points: &[Coordinate], from: Coordinate, to: Coordinate) -> bool {
    points.windows(2).any(|edge| segments_intersect(from, to, edge[0], edge[1]))
}

/// Java `DistanceCalculator.segmentsIntersect`, on flat coordinates.
pub fn segments_intersect(a1: Coordinate, a2: Coordinate, b1: Coordinate, b2: Coordinate) -> bool {
    let d1 = direction(b1, b2, a1);
    let d2 = direction(b1, b2, a2);
    let d3 = direction(a1, a2, b1);
    let d4 = direction(a1, a2, b2);
    let opposite = |a: f64, b: f64| a > 0.0 && b < 0.0 || a < 0.0 && b > 0.0;
    opposite(d1, d2) && opposite(d3, d4)
        || d1 == 0.0 && on_segment(b1, b2, a1)
        || d2 == 0.0 && on_segment(b1, b2, a2)
        || d3 == 0.0 && on_segment(a1, a2, b1)
        || d4 == 0.0 && on_segment(a1, a2, b2)
}

fn direction(a: Coordinate, b: Coordinate, c: Coordinate) -> f64 {
    (c.lat - a.lat) * (b.lon - a.lon) - (c.lon - a.lon) * (b.lat - a.lat)
}

fn on_segment(a: Coordinate, b: Coordinate, p: Coordinate) -> bool {
    a.lat.min(b.lat) <= p.lat && p.lat <= a.lat.max(b.lat) && a.lon.min(b.lon) <= p.lon && p.lon <= a.lon.max(b.lon)
}
