// The signatures of `aws.json` are made by botocore, the library of AWS.

use std::time::{Duration, UNIX_EPOCH};

use reqwest::{Client, header::HeaderMap};
use serde_json::Value;

use super::{is_region, sign, stamp};

#[test]
fn signs_as_the_library_of_aws() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../cli/tests/data/aws.json");
    let cases: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let now = UNIX_EPOCH + Duration::from_secs(1_767_323_045);
    for case in cases.as_array().unwrap() {
        let text = |key: &str| case[key].as_str().unwrap().to_owned();
        let headers = case["headers"].as_object().unwrap().iter();
        let headers: HeaderMap = headers
            .map(|(name, value)| (name.parse().unwrap(), value.as_str().unwrap().parse().unwrap()))
            .collect();
        let request = Client::new().request(text("method").parse().unwrap(), text("url"));
        let mut request = request.headers(headers).body(text("body")).build().unwrap();
        sign(&mut request, &text("service"), Some(&text("secret")), now).unwrap();
        let signed = request.headers()["authorization"].to_str().unwrap();
        assert_eq!(signed, text("authorization"), "{}", request.url());
    }
}

#[test]
fn knows_the_day() {
    for (seconds, text) in [
        (0, "19700101T000000Z"),
        (951_782_400, "20000229T000000Z"),
        (1_767_225_599, "20251231T235959Z"),
        (4_107_542_400, "21000301T000000Z"),
    ] {
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(seconds)), text);
    }
}

#[test]
fn knows_a_region() {
    assert!(["eu-west-1", "us-gov-west-1", "ap-southeast-2"].into_iter().all(is_region));
    assert!(!["s3", "my-bucket-1x", "bedrock-runtime", "a-1"].into_iter().any(is_region));
}
