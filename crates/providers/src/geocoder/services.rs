// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// 2014 - 2015 Stefaan Van Dooren (stefaan.vandooren@gmail.com), 2018 Olivier Girondel (olivier@biniou.info),
// 2020 Przemek Malolepszy (szogoon@gmail.com), 2021 Rafael Miquelino (rafaelmiquelino@gmail.com),
// 2024 容均致 (harryrong@rushanio.com), 2024 Matjaž Črnko (m.crnko@txt.i),
// Apache License 2.0. Modified: rewritten in Rust.

//! The request address and the answer format of every geocoding service.

use anyhow::{Context as _, Result, bail};
use fleet_core::json::{Json, JsonExt};

use super::Address;

pub struct Service {
    /// Request address in Java's `String.format` syntax, for latitude and longitude.
    pub template: String,
    pub parse: fn(&Json) -> Result<Option<Address>>,
    /// The service's own explanation of an empty answer.
    pub error: fn(&Json) -> Option<String>,
    /// Coordinates have to be shifted to China's datum first.
    pub chinese_datum: bool,
}

/// Name of the setting that is missing.
type Missing = &'static str;

impl Service {
    /// An unknown name means Google, as in Traccar.
    pub fn new(
        kind: &str,
        url: Option<String>,
        key: Option<String>,
        language: Option<String>,
    ) -> Result<Self, Missing> {
        let url = url.as_deref();
        // A service of one's own may work without a key. Traccar then sends the word `null`.
        let needed_key = || match (&key, url) {
            (Some(key), _) => Ok(key.as_str()),
            (None, Some(_)) => Ok("null"),
            (None, None) => Err("geocoder.key"),
        };
        let needed_url = || url.ok_or("geocoder.url");
        let or = |default: &str| url.unwrap_or(default).to_owned();
        let with = |base: String, options: &[(&str, &Option<String>)]| {
            options.iter().fold(base, |base, (name, value)| match value {
                Some(value) => format!("{base}&{name}={value}"),
                None => base,
            })
        };

        let service = |template: String, parse: fn(&Json) -> Result<Option<Address>>| Self {
            template,
            parse,
            error: |_| None,
            chinese_datum: false,
        };
        let chinese = |template: String, parse, error| Self { error, chinese_datum: true, ..service(template, parse) };

        Ok(match kind {
            "nominatim" | "locationiq" => {
                let (base, key) = if kind == "nominatim" {
                    (or("https://nominatim.openstreetmap.org/reverse"), key)
                } else {
                    let key = needed_key()?.to_owned();
                    (or("https://us1.locationiq.com/v1/reverse.php"), Some(key))
                };
                let base = format!("{base}?format=json&lat=%f&lon=%f&zoom=18&addressdetails=1");
                service(with(base, &[("key", &key), ("accept-language", &language)]), nominatim)
            }
            "gisgraphy" => {
                let base = or("http://services.gisgraphy.com/reversegeocoding/search");
                service(format!("{base}?format=json&lat=%f&lng=%f&from=1&to=1"), gisgraphy)
            }
            "mapquest" => {
                let base = or("http://www.mapquestapi.com/geocoding/v1/reverse");
                service(format!("{base}?key={}&location=%f,%f", needed_key()?), mapquest)
            }
            "opencage" => {
                let base = or("https://api.opencagedata.com/geocode/v1");
                let base = format!("{base}/json?q=%f,%f&no_annotations=1&key={}", needed_key()?);
                service(with(base, &[("language", &language)]), opencage)
            }
            "bingmaps" => {
                let base = needed_url()?;
                service(format!("{base}/Locations/%f,%f?key={}&include=ciso2", needed_key()?), bingmaps)
            }
            "factual" => {
                let base = or("https://api.factual.com/geotag");
                service(format!("{base}?latitude=%f&longitude=%f&KEY={}", needed_key()?), factual)
            }
            "geocodefarm" => {
                let base = "https://api.geocode.farm/reverse/?lat=%f&lon=%f".to_owned();
                service(with(base, &[("key", &key), ("lang", &language)]), geocodefarm)
            }
            "geocodexyz" => {
                service(with("https://geocode.xyz/%f,%f?geoit=JSON".to_owned(), &[("key", &key)]), geocodexyz)
            }
            "ban" => service("https://data.geopf.fr/geocodage/reverse?lat=%f&lon=%f".to_owned(), ban),
            "geocodejson" => {
                let base = format!("{}?lat=%f&lon=%f", or("https://photon.komoot.io/reverse"));
                service(with(base, &[("key", &key), ("lang", &language)]), geocodejson)
            }
            "here" => {
                let base = or("https://revgeocode.search.hereapi.com/v1/revgeocode");
                let base = format!("{base}?types=address&limit=1&at=%f,%f&apiKey={}", needed_key()?);
                service(with(base, &[("lang", &language)]), here)
            }
            "mapmyindia" => {
                service(format!("{}/{}/rev_geocode?lat=%f&lng=%f", needed_url()?, needed_key()?), mapmyindia)
            }
            "tomtom" => {
                let base = or("https://api.tomtom.com/search/2/reverseGeocode/");
                service(format!("{base}%f,%f.json?key={}", needed_key()?), tomtom)
            }
            "positionstack" => {
                let key = key.ok_or("geocoder.key")?;
                service(format!("http://api.positionstack.com/v1/reverse?access_key={key}&query=%f,%f"), positionstack)
            }
            "mapbox" => {
                let key = key.ok_or("geocoder.key")?;
                let base = "https://api.mapbox.com/geocoding/v5/mapbox.places/%2$f,%1$f.json";
                service(format!("{base}?access_token={key}"), mapbox)
            }
            "maptiler" => {
                let key = key.ok_or("geocoder.key")?;
                service(format!("https://api.maptiler.com/geocoding/%2$f,%1$f.json?key={key}"), maptiler)
            }
            "geoapify" => {
                let base = "https://api.geoapify.com/v1/geocode/reverse?format=json&lat=%f&lon=%f".to_owned();
                service(with(base, &[("apiKey", &key), ("lang", &language)]), geoapify)
            }
            "autonavi" => {
                let base = "https://restapi.amap.com/v3/geocode/regeo?output=json&location=%2$f,%1$f&extensions=all";
                chinese(with(base.to_owned(), &[("key", &key)]), autonavi, |json| loose(json, "info"))
            }
            "baidu" => {
                let base = "https://api.map.baidu.com/reverse_geocoding/v3/?output=json&location=%f,%f\
                    &coordtype=gcj02ll&extensions_poi=1";
                let mut template = with(base.to_owned(), &[("ak", &key), ("language", &language)]);
                if language.is_some() {
                    template.push_str("&language_auto=1");
                }
                chinese(template, baidu, |json| loose(json, "message"))
            }
            "tencent" => {
                let base = "https://apis.map.qq.com/ws/geocoder/v1/?location=%f,%f&get_poi=1&output=json";
                chinese(with(base.to_owned(), &[("key", &key)]), tencent, |json| loose(json, "message"))
            }
            "mygeocode" => {
                let base = format!("{}?lat=%f&lon=%f", or("https://api.mygeocode.com/v1/reverse"));
                let filled = |value: Option<String>| value.filter(|value| !value.is_empty());
                service(with(base, &[("key", &filled(key)), ("lang", &filled(language))]), mygeocode)
            }
            _ => {
                let base = or("https://maps.googleapis.com/maps/api/geocode/json?latlng=%f,%f");
                let template = with(base, &[("key", &key), ("language", &language)]);
                Self { error: |json| loose(json, "error_message"), ..service(template, google) }
            }
        })
    }
}

type Parsed = Result<Option<Address>>;

/// Text or nothing. Any other type makes the whole answer invalid.
fn text(json: &Json, key: &str) -> Result<Option<String>> {
    match json.get(key) {
        Some(Json::String(value)) => Ok(Some(value.clone())),
        Some(_) => bail!("field {key} is not text"),
        None => Ok(None),
    }
}

/// Text or nothing. Other types count as nothing.
fn loose(json: &Json, key: &str) -> Option<String> {
    json.get(key)?.as_str().map(str::to_owned)
}

/// The first of several fields that is there.
fn first_text(json: &Json, keys: &[&str]) -> Result<Option<String>> {
    keys.iter().find(|key| json.has(key)).map_or(Ok(None), |key| text(json, key))
}

/// The first of several fields that is there and not empty.
fn first_filled(json: &Json, keys: &[&str]) -> Result<Option<String>> {
    for key in keys {
        if let Some(value) = text(json, key)?.filter(|value| !value.is_empty()) {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

fn upper(value: Option<String>) -> Option<String> {
    value.map(|value| value.to_uppercase())
}

fn first(json: &Json) -> Result<&Json> {
    json.items().first().context("the answer has no entries")
}

fn google(json: &Json) -> Parsed {
    let Some(result) = json.child("results")?.items().first() else { return Ok(None) };
    let mut address = Address { formatted: text(result, "formatted_address")?, ..Address::default() };
    for component in result.child("address_components")?.items() {
        let value = component.string("short_name")?;
        for kind in component.child("types")?.items() {
            let field = match kind.as_str().unwrap_or_default() {
                "street_number" => &mut address.house,
                "route" => &mut address.street,
                "locality" => &mut address.settlement,
                "administrative_area_level_2" => &mut address.district,
                "administrative_area_level_1" => &mut address.state,
                "country" => &mut address.country,
                "postal_code" => &mut address.postcode,
                _ => continue,
            };
            *field = Some(value.to_owned());
            break;
        }
    }
    Ok(Some(address))
}

fn nominatim(json: &Json) -> Parsed {
    let Some(result) = json.get("address") else { return Ok(None) };
    Ok(Some(Address {
        formatted: text(json, "display_name")?,
        house: text(result, "house_number")?,
        street: text(result, "road")?,
        suburb: text(result, "suburb")?,
        settlement: first_text(result, &["village", "town", "city"])?,
        district: first_text(result, &["state_district", "region"])?,
        state: text(result, "state")?,
        country: upper(text(result, "country_code")?),
        postcode: text(result, "postcode")?,
    }))
}

fn gisgraphy(json: &Json) -> Parsed {
    let result = first(json.child("result")?)?;
    Ok(Some(Address {
        street: text(result, "streetName")?,
        settlement: text(result, "city")?,
        state: text(result, "state")?,
        country: text(result, "countryCode")?,
        formatted: text(result, "formatedFull")?,
        ..Address::default()
    }))
}

fn mapquest(json: &Json) -> Parsed {
    let Some(results) = json.get("results") else { return Ok(None) };
    let Some(locations) = first(results)?.get("locations") else { return Ok(None) };
    let location = first(locations)?;
    Ok(Some(Address {
        street: text(location, "street")?,
        settlement: text(location, "adminArea5")?,
        district: text(location, "adminArea4")?,
        state: text(location, "adminArea3")?,
        country: upper(text(location, "adminArea1")?),
        postcode: text(location, "postalCode")?,
        ..Address::default()
    }))
}

fn opencage(json: &Json) -> Parsed {
    let Some(results) = json.get("results") else { return Ok(None) };
    let result = first(results)?;
    let Some(location) = result.get("components") else { return Ok(None) };
    // House numbers may be numbers here.
    let house = ["house_number", "building"].iter().find_map(|key| location.get(key));
    Ok(Some(Address {
        formatted: text(result, "formatted")?,
        house: house.map(|value| value.as_str().map_or_else(|| value.to_string(), str::to_owned)),
        street: text(location, "road")?,
        suburb: text(location, "suburb")?,
        settlement: first_text(location, &["city_district", "city"])?,
        district: text(location, "county")?,
        state: text(location, "state")?,
        country: upper(text(location, "country_code")?),
        postcode: text(location, "postcode")?,
    }))
}

fn bingmaps(json: &Json) -> Parsed {
    let Some(sets) = json.get("resourceSets") else { return Ok(None) };
    let Some(location) = first(first(sets)?.child("resources")?)?.get("address") else { return Ok(None) };
    Ok(Some(Address {
        street: text(location, "addressLine")?,
        settlement: text(location, "locality")?,
        district: text(location, "adminDistrict2")?,
        state: text(location, "adminDistrict")?,
        country: upper(text(location, "countryRegionIso2")?),
        postcode: text(location, "postalCode")?,
        formatted: text(location, "formattedAddress")?,
        ..Address::default()
    }))
}

fn factual(json: &Json) -> Parsed {
    let Some(result) = json.child("response")?.get("data") else { return Ok(None) };
    let name = |key| result.get(key).map(|part| part.string("name").map(str::to_owned)).transpose();
    Ok(Some(Address {
        house: name("street_number")?,
        street: name("street_name")?,
        settlement: name("locality")?,
        district: name("county")?,
        state: name("region")?,
        country: name("country")?,
        postcode: name("postcode")?,
        ..Address::default()
    }))
}

fn geocodefarm(json: &Json) -> Parsed {
    let result = json.child("RESULTS")?.child("result")?.child("0")?;
    Ok(Some(Address {
        formatted: text(result, "formatted_address")?,
        house: text(result, "house_number")?,
        street: text(result, "street_name")?,
        settlement: text(result, "locality")?,
        state: text(result, "admin_1")?,
        country: text(result, "country")?,
        postcode: text(result, "postal_code")?,
        ..Address::default()
    }))
}

/// An answer without any of these fields, such as an error, gives an empty address, as in Traccar.
fn geocodexyz(json: &Json) -> Parsed {
    Ok(Some(Address {
        house: text(json, "stnumber")?,
        street: text(json, "staddress")?,
        settlement: text(json, "city")?,
        state: text(json, "region")?,
        country: text(json, "prov")?,
        postcode: text(json, "postal")?,
        ..Address::default()
    }))
}

fn geocodejson(json: &Json) -> Parsed {
    let Some(feature) = json.child("features")?.items().first() else { return Ok(None) };
    let properties = feature.child("properties")?;
    Ok(Some(Address {
        formatted: text(properties, "label")?,
        house: text(properties, "housenumber")?,
        street: text(properties, "street")?,
        settlement: text(properties, "city")?,
        district: text(properties, "district")?,
        state: text(properties, "state")?,
        country: upper(text(properties, "countrycode")?),
        postcode: text(properties, "postcode")?,
        ..Address::default()
    }))
}

fn ban(json: &Json) -> Parsed {
    Ok(geocodejson(json)?.map(|address| Address { country: Some("FR".to_owned()), ..address }))
}

fn here(json: &Json) -> Parsed {
    let Some(result) = first(json.child("items")?)?.get("address") else { return Ok(None) };
    Ok(Some(Address {
        formatted: text(result, "label")?,
        house: text(result, "houseNumber")?,
        street: text(result, "street")?,
        settlement: text(result, "city")?,
        district: text(result, "district")?,
        state: text(result, "state")?,
        country: upper(text(result, "countryCode")?),
        postcode: text(result, "postalCode")?,
        ..Address::default()
    }))
}

fn mapmyindia(json: &Json) -> Parsed {
    let Some(result) = json.child("results")?.items().first() else { return Ok(None) };
    Ok(Some(Address {
        formatted: text(result, "formatted_address")?,
        house: first_filled(result, &["house_number", "house_name"])?,
        street: text(result, "street")?,
        suburb: first_filled(result, &["locality", "sublocality", "subsublocality"])?,
        settlement: first_filled(result, &["city", "village"])?,
        district: first_text(result, &["district", "subDistrict"])?,
        state: text(result, "state")?,
        postcode: text(result, "pincode")?,
        ..Address::default()
    }))
}

fn tomtom(json: &Json) -> Parsed {
    let Some(addresses) = json.get("addresses") else { return Ok(None) };
    let location = first(addresses)?.child("address")?;
    Ok(Some(Address {
        house: text(location, "streetNumber")?,
        street: text(location, "street")?,
        settlement: text(location, "municipality")?,
        district: text(location, "municipalitySubdivision")?,
        state: text(location, "countrySubdivision")?,
        country: upper(text(location, "country")?),
        postcode: text(location, "postalCode")?,
        ..Address::default()
    }))
}

fn positionstack(json: &Json) -> Parsed {
    let Some(record) = json.get("data").and_then(|data| data.items().first()) else { return Ok(None) };
    Ok(Some(Address {
        formatted: loose(record, "label"),
        house: loose(record, "number"),
        street: loose(record, "street"),
        suburb: loose(record, "neighbourhood"),
        settlement: loose(record, "locality"),
        state: loose(record, "region"),
        country: loose(record, "country_code"),
        postcode: loose(record, "postal_code"),
        ..Address::default()
    }))
}

fn mapbox(json: &Json) -> Parsed {
    let features = json.child("features")?.items();
    let Some(nearest) = features.first() else { return Ok(None) };
    let mut address =
        Address { formatted: text(nearest, "place_name")?, house: text(nearest, "address")?, ..Address::default() };
    for feature in features {
        let value = feature.string("text")?;
        for kind in feature.child("place_type")?.items() {
            let field = match kind.as_str().unwrap_or_default() {
                "address" => &mut address.street,
                "neighborhood" => &mut address.suburb,
                "postcode" => &mut address.postcode,
                "locality" => &mut address.settlement,
                "district" | "place" => &mut address.district,
                "region" => &mut address.state,
                "country" => &mut address.country,
                _ => continue,
            };
            *field = Some(value.to_owned());
            break;
        }
    }
    Ok(Some(address))
}

fn maptiler(json: &Json) -> Parsed {
    let features = json.child("features")?.items();
    if features.is_empty() {
        return Ok(None);
    }
    let mut address = Address::default();
    for feature in features {
        let kind = first(feature.child("place_type")?)?.as_str().context("place_type is not text")?;
        let value = feature.string("text")?.to_owned();
        match kind {
            "street" => address.street = Some(value),
            "city" => address.settlement = Some(value),
            "county" => address.district = Some(value),
            "state" => address.state = Some(value),
            "country" => address.country = Some(value),
            _ => {}
        }
        if address.formatted.is_none() {
            address.formatted = Some(feature.string("place_name")?.to_owned());
        }
    }
    Ok(Some(address))
}

fn geoapify(json: &Json) -> Parsed {
    let Some(result) = json.child("results")?.items().first() else { return Ok(None) };
    Ok(Some(Address {
        // Traccar looks outside the result, where the service puts nothing.
        formatted: text(json, "formatted")?,
        house: text(result, "housenumber")?,
        street: text(result, "street")?,
        suburb: text(result, "suburb")?,
        settlement: text(result, "city")?,
        district: text(result, "district")?,
        state: text(result, "state")?,
        country: upper(text(result, "country_code")?),
        postcode: text(result, "postcode")?,
    }))
}

/// The object under a key, if it is one.
fn object<'a>(json: &'a Json, key: &str) -> Option<&'a Json> {
    json.get(key).filter(|value| value.is_object())
}

/// A field of the first entry in a list.
fn first_in(json: &Json, list: &str, key: &str) -> Option<String> {
    loose(json.get(list)?.items().first()?, key)
}

fn autonavi(json: &Json) -> Parsed {
    let Some(result) = object(json, "regeocode") else { return Ok(None) };
    let mut address = Address { formatted: loose(result, "formatted_address"), ..Address::default() };
    if let Some(parts) = object(result, "addressComponent") {
        address.house = object(parts, "building")
            .and_then(|building| loose(building, "name"))
            .or_else(|| first_in(result, "aois", "name"))
            .or_else(|| first_in(result, "pois", "name"));
        address.street = object(parts, "streetNumber").and_then(|street| loose(street, "street"));
        address.suburb = loose(parts, "township");
        address.district = loose(parts, "district");
        address.settlement = loose(parts, "city");
        address.state = loose(parts, "province");
        address.country = loose(parts, "country");
    }
    Ok(Some(address))
}

fn baidu(json: &Json) -> Parsed {
    let Some(result) = object(json, "result") else { return Ok(None) };
    let part = |key| object(result, "addressComponent").and_then(|parts| loose(parts, key));
    Ok(Some(Address {
        formatted: loose(result, "formatted_address"),
        house: first_in(result, "pois", "name"),
        street: part("street"),
        suburb: part("town"),
        district: part("district"),
        settlement: part("city"),
        state: part("province"),
        country: part("country"),
        ..Address::default()
    }))
}

fn tencent(json: &Json) -> Parsed {
    let Some(result) = object(json, "result") else { return Ok(None) };
    let part = |key| object(result, "address_component").and_then(|parts| loose(parts, key));
    let town = object(result, "address_reference").and_then(|reference| object(reference, "town"));
    Ok(Some(Address {
        formatted: loose(result, "address"),
        house: first_in(result, "pois", "title"),
        street: part("street"),
        district: part("district"),
        settlement: part("city"),
        state: part("province"),
        country: part("nation"),
        suburb: town.and_then(|town| loose(town, "title")),
        ..Address::default()
    }))
}

fn mygeocode(json: &Json) -> Parsed {
    let Some(result) = object(json, "result") else { return Ok(None) };
    let part = |key| object(result, "components").and_then(|parts| loose(parts, key));
    Ok(Some(Address {
        formatted: loose(result, "formatted"),
        house: part("house_number"),
        street: part("road"),
        suburb: part("suburb"),
        settlement: part("city"),
        district: part("county"),
        state: part("state"),
        postcode: part("postcode"),
        country: upper(part("country_code")),
    }))
}
