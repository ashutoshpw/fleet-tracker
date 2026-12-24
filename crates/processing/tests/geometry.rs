//! Traccar's `GeofenceCircleTest`, `GeofencePolygonTest`, `GeofencePolylineTest` and `DistanceCalculatorTest`.

use fleet_core::util::geo;
use fleet_processing::geofence::{Coordinate, Geometry, segments_intersect};

const POLYGON: &str = "POLYGON ((55.75474 37.61823, 55.75513 37.61888, 55.7535 37.6222, 55.75315 37.62165))";

fn shape(wkt: &str) -> Geometry {
    Geometry::parse(wkt, 0.0).unwrap()
}

#[test]
fn shapes_print_as_they_were_read() {
    for wkt in [
        "CIRCLE (55.75414 37.6204, 100)",
        POLYGON,
        "LINESTRING (55.75474 37.61823, 55.75513 37.61888, 55.7535 37.6222, 55.75315 37.62165)",
    ] {
        assert_eq!(shape(wkt).to_wkt(), wkt);
    }
}

#[test]
fn circle() {
    let circle = shape("CIRCLE (55.75414 37.6204, 100)");
    assert!(circle.contains_point(55.75477, 37.62025));
    assert!(!circle.contains_point(55.75545, 37.61921));
    assert!(circle.intersects_segment(55.75214, 37.6204, 55.75614, 37.6204));
    assert!(!circle.intersects_segment(55.76414, 37.6204, 55.77414, 37.6204));
}

#[test]
fn polygon() {
    let polygon = shape(POLYGON);
    assert!(polygon.contains_point(55.75476, 37.61915));
    assert!(!polygon.contains_point(55.75545, 37.61921));
    assert!(polygon.intersects_segment(55.7520, 37.61915, 55.7560, 37.61915));
    assert!(!polygon.intersects_segment(55.76, 37.61915, 55.77, 37.61915));
}

#[test]
fn polygon_area() {
    let polygon = shape(
        "POLYGON((-23.559204099194772 148.8653145299711, -23.6000443437826 148.85956016213583, \
         -23.600411843430095 148.89462111436828, -23.5626384786532 148.90278297873897, \
         -23.5574863232753 148.88137329347367, -23.559204099194772 148.8653145299711))",
    );
    assert!((polygon.area() - 17.0).abs() <= 1.0, "{}", polygon.area());
}

#[test]
fn polygon_across_the_date_line() {
    let polygon = shape("POLYGON ((66.9494 179.838, 66.9508 -179.8496, 66.8406 -180.0014))");
    assert!(polygon.contains_point(66.9015, -180.0096));
    assert!(polygon.contains_point(66.9015, 179.991));
    assert!(!polygon.contains_point(66.8368, -179.8792));
}

#[test]
fn polygon_across_greenwich() {
    let polygon = shape("POLYGON ((51.1966 -0.6207, 51.1897 0.4147, 50.9377 0.5136, 50.8675 -0.6082))");
    assert!(polygon.contains_point(51.0466, -0.0165));
    assert!(polygon.contains_point(51.0466, 0.018));
    assert!(!polygon.contains_point(50.9477, 0.5836));
}

#[test]
fn polyline() {
    let line = |wkt, distance| Geometry::parse(wkt, distance).unwrap();
    let short = "LINESTRING (56.83777 60.59833, 56.83766 60.5968)";
    assert!(line(short, 35.0).contains_point(56.83801, 60.59748));
    assert!(!line(short, 15.0).contains_point(56.83801, 60.59748));
    assert!(line(short, 0.0).intersects_segment(56.837, 60.597565, 56.8384, 60.597565));
    assert!(!line(short, 0.0).intersects_segment(56.8, 60.5, 56.81, 60.51));

    let long = line("LINESTRING (56.836 60.6126, 56.8393 60.6114, 56.83887 60.60811, 56.83782 60.5988)", 15.0);
    assert!(long.contains_point(56.83847, 60.60458));
    assert!(!long.contains_point(56.83764, 60.59725));
    assert!(!long.contains_point(56.83861, 60.60822));

    let date_line = line("LINESTRING (66.9494 179.838, 66.9508 -179.8496)", 25.0);
    assert!(date_line.contains_point(66.95, 180.0));
    assert!(!date_line.contains_point(66.96, 180.0));
    assert!(!date_line.contains_point(66.9509, -179.83));
}

#[test]
fn unreadable_shapes_are_errors() {
    for wkt in [
        "",
        "CIRCLE",
        "CIRCLE (55.75414 37.6204)",
        "CIRCLE (a b, 100)",
        "POLYGON ((1))",
        "POLYGON ((1 2 3, 4 5))",
        "LINESTRING (1 x)",
        "POINT (1 2)",
        "żółć",
    ] {
        assert!(Geometry::parse(wkt, 0.0).is_err(), "{wkt:?}");
    }
}

#[test]
fn distances() {
    assert!((geo::distance(0.0, 0.0, 0.05, 0.05) - 7863.0).abs() < 10.0);
    let to_line =
        |latitude, longitude| geo::distance_to_line((latitude, longitude), (56.83777, 60.59833), (56.83766, 60.5968));
    assert!((to_line(56.83801, 60.59748) - 33.0).abs() < 5.0);
    assert!((to_line(56.83753, 60.59508) - 105.0).abs() < 5.0);
}

#[test]
fn segments() {
    let point = |lat, lon| Coordinate { lat, lon };
    let intersect = |a: [f64; 4], b: [f64; 4]| {
        segments_intersect(point(a[0], a[1]), point(a[2], a[3]), point(b[0], b[1]), point(b[2], b[3]))
    };
    assert!(intersect([0.0, 0.0, 2.0, 2.0], [0.0, 2.0, 2.0, 0.0]));
    assert!(!intersect([0.0, 0.0, 1.0, 1.0], [2.0, 2.0, 3.0, 3.0]));
    assert!(intersect([0.0, 0.0, 2.0, 2.0], [2.0, 2.0, 4.0, 0.0]));
    assert!(intersect([0.0, 0.0, 2.0, 0.0], [1.0, 0.0, 3.0, 0.0]));
}
