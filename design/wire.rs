//! Structural tests only. Rule parsing and zone lookup happen after decoding.
use serde::Deserialize;
use serde_json::{json, Value};

// Check duplicates before conversion to Value can overwrite keys. Unknown
// fields are rejected even when a later duplicate would have been valid.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    include: Vec<Source>,
    exclude: Vec<Source>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Source {
    language: String,
    profile: String,
    text: String,
    zone: Option<String>,
    tzdb: Option<String>,
    gap: Option<String>,
    overlap: Option<String>,
}

fn valid(input: &str, validator: &jsonschema::Validator) -> bool {
    let Ok(doc) = serde_json::from_str::<Document>(input) else {
        return false;
    };
    doc.version == 1
        && doc.include.len() <= 256
        && doc.exclude.len() <= 256
        && serde_json::from_str::<Value>(input).is_ok_and(|v| validator.is_valid(&v))
}

#[test]
fn fixtures() {
    let schema: Value = serde_json::from_str(include_str!("schedule.schema.json")).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let check = |doc: Value| valid(&doc.to_string(), &validator);
    let raw = include_str!("example.json");
    assert!(valid(raw, &validator));
    let doc: Value = serde_json::from_str(raw).unwrap();
    let source = &doc["include"][0];
    assert_eq!(
        source["text"],
        "DTSTART:20250101T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20250102T090000Z\r\n"
    );
    assert!(check(json!({"version":1,"include":[],"exclude":[]})));
    assert!(!valid(
        &raw.replace("\"version\":", "\"version\":2,\"version\":"),
        &validator
    ));
    assert!(!valid(
        &raw.replace("\"text\":", "\"text\":\"other\",\"text\":"),
        &validator
    ));
    for (field, value) in [
        ("version", json!(2)),
        ("extra", json!(true)),
        ("include", json!(vec![source; 257])),
    ] {
        let mut bad = doc.clone();
        bad[field] = value;
        assert!(!check(bad));
    }
    assert!(!check(json!({"version":1})));
    let accepts = |s: &Value| check(json!({"version":1,"include":[source],"exclude":[s]}));
    for (lang, text) in [
        ("cronie-five-v1", "0 9 1 * MON"),
        ("quartz-v1", "0 0 9 ? * MON#2"),
        ("temporal-cron-v1", "0 9 1 * MON 2030"),
        (
            "ical-fragment-v1",
            "DTSTART;TZID=America/New_York:20250101T090000\r\nRRULE:FREQ=DAILY\r\n",
        ),
        (
            "jscalendar-v1",
            r#"{"@type":"Event","start":"2025-01-01T09:00:00","timeZone":"America/New_York"}"#,
        ),
    ] {
        let mut s = json!({"language":lang,"text":text,"zone":"America/New_York","tzdb":"2025a","profile":"explicit-v1","gap":"skip","overlap":"both"});
        assert!(accepts(&s));
        for key in ["gap", "overlap", "zone", "tzdb"] {
            let mut bad = s.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(!accepts(&bad));
        }
        for (key, value) in [
            ("language", "unknown"),
            ("text", ""),
            ("gap", "both"),
            ("overlap", "transition"),
        ] {
            let mut bad = s.clone();
            bad[key] = json!(value);
            assert!(!accepts(&bad));
        }
        s["profile"] = json!(match lang {
            "temporal-cron-v1" => "temporal-calendar-v1",
            "ical-fragment-v1" => "rfc5545-eid4271-v1",
            "jscalendar-v1" => "rfc8984-v1",
            _ => "temporal-calendar-v1",
        });
        assert!(!accepts(&s));
        s.as_object_mut()
            .unwrap()
            .retain(|k, _| k != "gap" && k != "overlap");
        if matches!(lang, "ical-fragment-v1" | "jscalendar-v1") {
            s.as_object_mut().unwrap().remove("zone");
        }
        assert_eq!(accepts(&s), !matches!(lang, "cronie-five-v1" | "quartz-v1"));
    }
}
