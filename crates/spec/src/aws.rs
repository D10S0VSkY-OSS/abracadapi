//! The name that a service of AWS has in its signatures. It is not always the one of its address.

/// What the services whose name changes have before the region.
const OTHERS: [(&str, &str); 33] = [
    ("api.tunneling.iot", "IoTSecuredTunneling"),
    ("appstream2", "appstream"),
    ("bedrock-agent", "bedrock"),
    ("bedrock-agent-runtime", "bedrock"),
    ("bedrock-data-automation", "bedrock"),
    ("bedrock-data-automation-runtime", "bedrock"),
    ("bedrock-runtime", "bedrock"),
    ("catalog.marketplace", "aws-marketplace"),
    ("cloudhsmv2", "cloudhsm"),
    ("contact-lens", "connect"),
    ("data-ats.iot", "iotdata"),
    ("data.iot", "iotdata"),
    ("data.jobs.iot", "iot-jobs-data"),
    ("email", "ses"),
    ("entitlement.marketplace", "aws-marketplace"),
    ("forecastquery", "forecast"),
    ("ivsrealtime", "ivs"),
    ("mail-manager", "ses"),
    ("memory-db", "memorydb"),
    ("metering.marketplace", "aws-marketplace"),
    ("migrationhub-config", "mgh"),
    ("models-v2-lex", "lex"),
    ("oidc", "sso-oauth"),
    ("participant.connect", "execute-api"),
    ("personalize-events", "personalize"),
    ("personalize-runtime", "personalize"),
    ("pinpoint", "mobiletargeting"),
    ("portal.sso", "awsssoportal"),
    ("runtime-v2-lex", "lex"),
    ("s3-control", "s3"),
    ("servicecatalog-appregistry", "servicecatalog"),
    ("data-signer", "signer"),
    ("sms-voice.pinpoint", "sms-voice"),
];

/// The service of an address: `https://email.eu-west-1.amazonaws.com` is `ses`. Any other host
/// is an API of a company in API Gateway.
pub(crate) fn service(url: &str) -> String {
    let host = url.split("://").nth(1).unwrap_or_default().split(['/', ':']).next();
    let before = host.and_then(|host| host.split_once(".amazonaws.com"));
    let Some((before, _)) = before else { return "execute-api".to_owned() };
    let is_name = |label: &&str| !is_region(label) && *label != "dualstack";
    let labels: Vec<&str> = before.split('.').filter(is_name).collect();
    let other = OTHERS.iter().find(|(name, _)| *name == labels.join("."));
    let name = other.map(|(_, name)| *name).or_else(|| labels.last().copied());
    name.unwrap_or("execute-api").to_owned()
}

/// The region that an address says.
pub fn region(url: &str) -> Option<&str> {
    url.split(['/', '.', ':']).find(|label| is_region(label))
}

/// `eu-west-1`
fn is_region(label: &str) -> bool {
    let is_end = |end: &str| end.chars().all(|c| c.is_ascii_digit()) && !end.is_empty();
    let end = label.rsplit_once('-').filter(|(_, end)| is_end(end));
    end.is_some_and(|(start, _)| start.contains('-') && !start.contains(|c: char| c.is_numeric()))
}
