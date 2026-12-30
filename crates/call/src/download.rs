use std::time::Duration;

use anyhow::{Result, bail};
use reqwest::Client;

const LONGEST: Duration = Duration::from_secs(120);

/// The text of a public address, and the host that gave it in the end, such as
/// `https://a.test`. It carries no credential, so it may go to another host; from
/// `https`, never to `http`.
pub fn download(url: &str) -> Result<(String, String)> {
    let client = Client::builder()
        .user_agent(concat!("abracadapi/", env!("CARGO_PKG_VERSION")))
        .https_only(url.starts_with("https://"))
        .timeout(LONGEST)
        .build()?;
    let work = async {
        let response = client.get(url).send().await?;
        let status = response.status();
        let host = response.url().origin().ascii_serialization();
        Ok::<_, reqwest::Error>((status, response.text().await?, host))
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let (status, text, host) = runtime.block_on(work).map_err(reqwest::Error::without_url)?;
    if !status.is_success() {
        bail!("it answered {status}");
    }
    Ok((text, host))
}
