//! Bounded, provider-neutral evidence packets. Public fetch cannot access local networks.
use crate::{text, Call, Output};
use reqwest::{Client, Url};
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};
use uuid::Uuid;
const MAX_BODY: usize = 1_500_000;
fn client(seconds: u64) -> Result<Client, String> {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(seconds))
        .build()
        .map_err(|_| "Could not initialize web connection.".into())
}
pub async fn read_body(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
    if !response.status().is_success() {
        return Err(format!(
            "Provider returned HTTP {}.",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BODY as u64)
    {
        return Err("Response exceeded size limit.".into());
    }
    let mut bytes = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Response interrupted.")?
    {
        if bytes.len() + chunk.len() > MAX_BODY {
            return Err("Response exceeded size limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
async fn read_json(r: reqwest::Response) -> Result<Value, String> {
    serde_json::from_slice(&read_body(r).await?)
        .map_err(|_| "Provider returned invalid JSON.".into())
}
pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => public_v4(v),
        IpAddr::V6(v) => {
            if let Some(mapped) = v.to_ipv4_mapped() {
                return public_v4(mapped);
            }
            let n = u128::from(v);
            let first = v.segments()[0];
            v != Ipv6Addr::UNSPECIFIED
                && v != Ipv6Addr::LOCALHOST
                && (first & 0xfe00) != 0xfc00
                && (first & 0xffc0) != 0xfe80
                && (first & 0xff00) != 0xff00
                && (n >> 96) != 0x20010db8
                && (0x2000..0x4000).contains(&first)
        }
    }
}
fn public_v4(v: Ipv4Addr) -> bool {
    let o = v.octets();
    !v.is_private()
        && !v.is_loopback()
        && !v.is_link_local()
        && !v.is_broadcast()
        && !v.is_documentation()
        && !v.is_unspecified()
        && !v.is_multicast()
        && o[0] != 0
        && o[0] < 224
        && !(o[0] == 100 && (64..=127).contains(&o[1]))
        && !(o[0] == 198 && (o[1] == 18 || o[1] == 19))
        && !(o[0] == 192 && o[1] == 0 && o[2] == 0)
}
pub fn public_url(raw: &str) -> Result<Url, String> {
    let u = Url::parse(raw).map_err(|_| "Invalid source URL.")?;
    if !matches!(u.scheme(), "https" | "http")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some_and(|p| p != 80 && p != 443)
    {
        return Err("Only public HTTP(S) sources without credentials are allowed.".into());
    }
    let h = u
        .host_str()
        .ok_or("Missing host.")?
        .trim_matches(['[', ']']);
    if h.eq_ignore_ascii_case("localhost")
        || h.ends_with(".local")
        || h.ends_with(".localhost")
        || h.parse::<IpAddr>().is_ok_and(|ip| !public_ip(ip))
    {
        return Err("Private/local source URLs are blocked.".into());
    }
    Ok(u)
}
pub async fn fetch_public(raw: &str) -> Result<String, String> {
    let mut u = public_url(raw)?;
    for _ in 0..4 {
        let host = u.host_str().unwrap().trim_matches(['[', ']']).to_owned();
        let port = u.port_or_known_default().unwrap();
        let addresses: Vec<SocketAddr> = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::net::lookup_host((host.as_str(), port)),
        )
        .await
        .map_err(|_| "Source DNS timed out.")?
        .map_err(|_| "Source DNS failed.")?
        .collect();
        if addresses.is_empty() || addresses.iter().any(|a| !public_ip(a.ip())) {
            return Err("Source resolves to a private or unsupported address.".into());
        }
        let c = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve_to_addrs(&host, &addresses)
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| "Cannot initialize source fetch.")?;
        let r = c
            .get(u.clone())
            .header(
                "User-Agent",
                "LocalAssistant/0.1 (user-requested retrieval)",
            )
            .send()
            .await
            .map_err(|_| "Source could not be fetched.")?;
        if r.status().is_redirection() {
            let target = r
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or("Redirect has no location.")?;
            u = public_url(u.join(target).map_err(|_| "Invalid redirect.")?.as_str())?;
            continue;
        }
        let mime = r
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !mime.starts_with("text/html") && !mime.starts_with("text/plain") {
            return Err("Source is not a supported text page.".into());
        }
        return String::from_utf8(read_body(r).await?)
            .map_err(|_| "Source text is not UTF-8.".into());
    }
    Err("Too many source redirects.".into())
}
pub fn passages(html: &str, query: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let selector = Selector::parse("main p,article p,main li,article li,table tr").unwrap();
    let fallback = Selector::parse("p").unwrap();
    let words: Vec<_> = query
        .to_lowercase()
        .split_whitespace()
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect();
    let mut rows: Vec<(usize, String)> = vec![];
    let elements = doc.select(&selector).take(500).collect::<Vec<_>>();
    let elements = if elements.is_empty() {
        doc.select(&fallback).take(500).collect()
    } else {
        elements
    };
    for e in elements {
        let raw = e.text().collect::<Vec<_>>().join(" ");
        let s = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.len() < 30 {
            continue;
        }
        let low = s.to_lowercase();
        let score = words.iter().filter(|w| low.contains(w.as_str())).count();
        let short = s.chars().take(850).collect::<String>();
        if !rows.iter().any(|(_, t)| t == &short) {
            rows.push((score, short));
        }
    }
    rows.sort_by_key(|a| std::cmp::Reverse(a.0));
    rows.into_iter().take(4).map(|(_, s)| s).collect()
}
fn search_body(a: &Value) -> Value {
    let research = text(a, "depth") == "research";
    let mut body = json!({"q":text(a,"question"),"count":if research {20}else{5},"maximum_number_of_urls":if research {5}else{3},"maximum_number_of_tokens":if research {2500}else{1500},"maximum_number_of_tokens_per_url":512,"context_threshold_mode":"balanced","enable_source_metadata":true,"search_lang":a["language"].as_str().unwrap_or("en")});
    let freshness = match a["freshness"].as_str() {
        Some("day") => Some("pd"),
        Some("week") => Some("pw"),
        Some("month") => Some("pm"),
        Some("year") => Some("py"),
        _ => None,
    };
    if let Some(value) = freshness {
        body["freshness"] = json!(value);
    }
    body
}
fn search_packet(
    request: &str,
    query: &str,
    research: bool,
    freshness: &str,
    v: &Value,
) -> Result<Output, String> {
    let mut sources: Vec<Value> = vec![];
    let mut used = 0usize;
    let limit = if research { 6000usize } else { 3600 };
    let mut seen = std::collections::HashSet::new();
    for item in v["grounding"]["generic"].as_array().into_iter().flatten() {
        if sources.len() >= if research { 5 } else { 3 } {
            break;
        }
        let Some(url) = item["url"].as_str() else {
            continue;
        };
        if public_url(url).is_err() || sources.iter().any(|s| s["url"] == url) {
            continue;
        }
        let mut excerpts = vec![];
        let mut source_used = 0usize;
        for snippet in item["snippets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(4)
        {
            let normalized = snippet.split_whitespace().collect::<Vec<_>>().join(" ");
            if normalized.is_empty() || !seen.insert(normalized.clone()) {
                continue;
            }
            let available = limit
                .saturating_sub(used)
                .min(1800usize.saturating_sub(source_used));
            if available < 50 {
                break;
            }
            let part = normalized
                .chars()
                .take(available.min(1200))
                .collect::<String>();
            let count = part.chars().count();
            used += count;
            source_used += count;
            excerpts.push(part);
        }
        if excerpts.is_empty() {
            continue;
        }
        let meta = &v["sources"][url];
        sources.push(json!({"id":Uuid::new_v4().to_string(),"url":url,"title":item["title"].as_str().unwrap_or("Source").chars().take(250).collect::<String>(),"excerpts":excerpts,"published_at":null,"provider_dates":meta["age"],"provider_fetched_at":meta["fetched_content_timestamp"],"retrieved_at":chrono::Utc::now().to_rfc3339(),"retrieval_method":"provider_extract"}));
    }
    if sources.is_empty() {
        return Err("Search returned no usable evidence.".into());
    }
    let mut out = Output::completed(
        request,
        "Retrieved sources. Answer only from the supplied evidence.",
        json!({"query":query,"evidence":sources,"evidence_chars":used,"depth":if research {"research"}else{"quick"},"freshness_filter":freshness,"status":"retrieved","publication_dates_verified":false}),
    );
    out.sources = sources;
    out.verification = "provider_extracted_evidence_not_independent_fact_verification".into();
    Ok(out)
}
pub async fn run(
    request: &str,
    call: &Call,
    key: Option<&str>,
    cached_source: Option<Value>,
) -> Result<Output, String> {
    crate::validate(&call.tool_id, &call.arguments)?;
    let a = &call.arguments;
    match call.tool_id.as_str() {
        "web.research" => {
            let key = key
                .filter(|s| !s.is_empty())
                .ok_or("Add a Brave Search API key in Tools settings. No search was sent.")?;
            let query = text(a, "question");
            let depth = text(a, "depth");
            let body = search_body(a);
            let r = client(if depth == "research" { 23 } else { 7 })?
                .post("https://api.search.brave.com/res/v1/llm/context")
                .header("X-Subscription-Token", key)
                .json(&body)
                .send()
                .await
                .map_err(|_| "Search unavailable or timed out. No answer was invented.")?;
            let v = read_json(r).await?;
            search_packet(
                request,
                &query,
                depth == "research",
                &text(a, "freshness"),
                &v,
            )
        }
        "web.source.read" => {
            let source = cached_source.ok_or("Source ID is unknown or expired. Search again.")?;
            let url = text(&source, "url");
            let html = fetch_public(&url).await?;
            let parts = passages(&html, &text(a, "query"));
            if parts.is_empty() {
                return Err("No readable passages were found.".into());
            }
            let mut out = Output::completed(
                request,
                "Source passages retrieved.",
                json!({"passages":parts}),
            );
            out.sources = vec![source];
            out.verification = "public_page_fetched".into();
            Ok(out)
        }
        "weather.forecast" => {
            let c = client(7)?;
            let city = text(a, "place");
            let geo = read_json(
                c.get("https://geocoding-api.open-meteo.com/v1/search")
                    .query(&[
                        ("name", city.as_str()),
                        ("count", "3"),
                        ("language", "en"),
                        ("format", "json"),
                    ])
                    .send()
                    .await
                    .map_err(|_| "Weather place lookup failed.")?,
            )
            .await?;
            let places = geo["results"]
                .as_array()
                .filter(|p| !p.is_empty())
                .ok_or("No matching place. Specify city and country.")?;
            if places.len() > 1
                && places[0]["name"] == places[1]["name"]
                && places[0]["country_code"] != places[1]["country_code"]
            {
                return Err(format!(
                    "Several places match: {}. Specify country/region.",
                    places
                        .iter()
                        .map(|p| format!(
                            "{}, {}",
                            p["name"].as_str().unwrap_or(""),
                            p["country"].as_str().unwrap_or("")
                        ))
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            }
            let p = &places[0];
            let lat = p["latitude"].as_f64().ok_or("Missing coordinates.")?;
            let lon = p["longitude"].as_f64().ok_or("Missing coordinates.")?;
            let url=format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,apparent_temperature,precipitation,weather_code&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max&forecast_days=2&timezone=auto");
            let v = read_json(
                c.get(&url)
                    .send()
                    .await
                    .map_err(|_| "Weather provider unavailable.")?,
            )
            .await?;
            for value in [
                &v["current"]["temperature_2m"],
                &v["current"]["apparent_temperature"],
                &v["current"]["precipitation"],
                &v["daily"]["temperature_2m_min"][1],
                &v["daily"]["temperature_2m_max"][1],
                &v["daily"]["precipitation_probability_max"][1],
            ] {
                if value.as_f64().is_none() {
                    return Err("Forecast is missing requested observations.".into());
                }
            }
            let mut out = Output::completed(
                request,
                format!(
                    "{}: {}°C now; feels like {}°C; precipitation {} mm. Tomorrow {}–{}°C, rain probability {}%.",
                    p["name"].as_str().unwrap_or("Location"),
                    v["current"]["temperature_2m"],
                    v["current"]["apparent_temperature"],
                    v["current"]["precipitation"],
                    v["daily"]["temperature_2m_min"][1],
                    v["daily"]["temperature_2m_max"][1],
                    v["daily"]["precipitation_probability_max"][1]
                ),
                json!({"place":p,"forecast":v}),
            );
            out.sources = vec![
                json!({"id":Uuid::new_v4().to_string(),"title":"Open-Meteo forecast","url":url}),
            ];
            out.verification = "structured_provider_observation".into();
            Ok(out)
        }
        "currency.reference" => {
            let code = text(a, "currency").to_uppercase();
            if code.len() != 3 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err("Use a three-letter currency code, e.g. EUR.".into());
            }
            let url = format!("https://api.nbp.pl/api/exchangerates/rates/a/{code}/?format=json");
            let v = read_json(
                client(7)?
                    .get(&url)
                    .send()
                    .await
                    .map_err(|_| "NBP unavailable.")?,
            )
            .await?;
            let rate = &v["rates"][0];
            if rate["mid"].as_f64().is_none() || rate["effectiveDate"].as_str().is_none() {
                return Err("Rate provider returned incomplete data.".into());
            }
            let mut out = Output::completed(
                request,
                format!(
                    "1 {code} = {} PLN, NBP reference rate dated {}.",
                    rate["mid"],
                    rate["effectiveDate"].as_str().unwrap_or("unknown")
                ),
                v,
            );
            out.sources = vec![
                json!({"id":Uuid::new_v4().to_string(),"title":"NBP reference rate","url":url}),
            ];
            out.verification = "dated_reference_rate_not_retail_quote".into();
            Ok(out)
        }
        _ => Err("Unknown web operation.".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_packets_bound_deduplicate_and_preserve_date_uncertainty() {
        let body = search_body(
            &json!({"question":"current research","depth":"research","freshness":"week"}),
        );
        assert_eq!(body["freshness"], "pw");
        assert_eq!(body["maximum_number_of_urls"], 5);
        let rows=(0..10).map(|i|json!({"url":format!("https://example.com/{i}"),"title":"Result","snippets":["Repeated evidence",format!("{i} {}","data ".repeat(1000))]})).collect::<Vec<_>>();
        let out = search_packet(
            "r",
            "research",
            true,
            "week",
            &json!({"grounding":{"generic":rows},"sources":{}}),
        )
        .unwrap();
        assert!(out.data["evidence_chars"].as_u64().unwrap() <= 6000);
        assert!(out.sources.len() <= 5);
        assert_eq!(out.data["publication_dates_verified"], false);
        assert!(out.sources.iter().all(|s| s["published_at"].is_null()));
        assert_eq!(
            out.sources
                .iter()
                .flat_map(|s| s["excerpts"].as_array().unwrap())
                .filter(|s| **s == "Repeated evidence")
                .count(),
            1
        );
        assert!(search_packet(
            "r",
            "q",
            false,
            "",
            &json!({"grounding":{"generic":[{"url":"http://127.0.0.1/","snippets":["private"]}]}})
        )
        .is_err());
    }
    #[test]
    fn rejects_private_addresses_and_credentials() {
        for url in [
            "http://127.0.0.1/x",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://169.254.169.254/",
            "http://10.1.2.3/",
            "file:///etc/passwd",
            "https://x:y@example.com/",
            "http://localhost:80/",
            "http://host.local/",
            "http://100.64.0.1/",
        ] {
            assert!(public_url(url).is_err(), "{url}");
        }
        assert!(public_url("https://www.rust-lang.org/").is_ok());
    }
    #[test]
    fn passages_are_relevant_deduplicated_and_bounded() {
        let html="<nav>ignore me</nav><main><p>Weather tomorrow will be rainy in the city, with a temperature of 12 degrees.</p><p>Another unrelated paragraph containing sufficient words to pass the length filter.</p><p>Weather tomorrow will be rainy in the city, with a temperature of 12 degrees.</p></main>";
        let p = passages(html, "weather tomorrow");
        assert_eq!(p.len(), 2);
        assert!(p[0].starts_with("Weather"));
        assert!(!p.join("").contains("ignore me"));
    }
}
