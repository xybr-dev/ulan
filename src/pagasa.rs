use laravel::cache;
use laravel::http::client;
use laravel::time::tz::{Offset, TimeZone};
use laravel::time::{SignedDuration, Timestamp, ToSpan, civil};
use serde::{Serialize, Serializer};

const VISAYAS_PAGE: &str = "https://www.pagasa.dost.gov.ph/regional-forecast/visprsd";
const PAGE_KEY: &str = "pagasa:visprsd";
const FAILURE_KEY: &str = "pagasa:visprsd:failure";
const FAILURE_MEMORY_SECONDS: i64 = 45;

/// PAGASA publishes Philippine time, a fixed UTC+8 with no daylight saving.
const PHILIPPINE_TIME: Offset = Offset::constant(8);

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("the thunderstorms section was not found; PAGASA may have changed the page")]
    SectionNotFound,
    #[error("couldn't read the issue time from {0:?}")]
    IssueTime(String),
    #[error("couldn't read the advisory number from {0:?}")]
    AdvisoryNumber(String),
    #[error("couldn't read a duration from {0:?}")]
    Horizon(String),
    #[error("{0:?} has no recognisable forecast")]
    Forecast(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Product {
    Advisory(Advisory),
    Watch(Watch),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Advisory {
    pub number: u32,
    pub issued_at: Timestamp,
    pub expected: Option<Statement>,
    pub experienced: Option<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Watch {
    pub issued_at: Timestamp,
    pub areas: Vec<Area>,
    pub horizon: Horizon,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub areas: Vec<Area>,
    pub horizon: Horizon,
}

/// A province with the municipalities PAGASA named, or the whole province when none are listed.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub province: String,
    pub municipalities: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horizon {
    pub min: SignedDuration,
    pub max: SignedDuration,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Window {
    #[serde(serialize_with = "serialize_local")]
    pub from: Timestamp,
    #[serde(serialize_with = "serialize_local")]
    pub to: Timestamp,
}

impl Area {
    pub fn is_whole_province(&self) -> bool {
        self.municipalities.is_empty()
    }
}

impl Advisory {
    /// An advisory looks only as far ahead as its longest statement.
    pub fn valid_until(&self) -> Timestamp {
        let longest = [&self.expected, &self.experienced]
            .into_iter()
            .flatten()
            .map(|statement| statement.horizon.max)
            .max()
            .unwrap_or_default();

        self.issued_at + longest
    }

    /// When the rain is due to arrive.
    pub fn expected_window(&self) -> Option<Window> {
        let statement = self.expected.as_ref()?;

        Some(Window {
            from: self.issued_at + statement.horizon.min,
            to: self.issued_at + statement.horizon.max,
        })
    }

    /// From the issue time until the rain may stop persisting.
    pub fn experienced_window(&self) -> Option<Window> {
        let statement = self.experienced.as_ref()?;

        Some(Window {
            from: self.issued_at,
            to: self.issued_at + statement.horizon.max,
        })
    }
}

impl Watch {
    pub fn window(&self) -> Window {
        Window {
            from: self.issued_at,
            to: self.issued_at + self.horizon.max,
        }
    }
}

/// PAGASA's page couldn't be fetched or read.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Unavailable(String);

/// The current products from PAGASA's Visayas page, fetched at most once every two minutes.
/// After a failure, PAGASA is left alone for a short while and the same failure is returned.
pub async fn current_products() -> Result<Vec<Product>, Unavailable> {
    if let Ok(Some(reason)) = cache::get::<String>(FAILURE_KEY).await {
        return Err(Unavailable(reason));
    }

    match fetch_products().await {
        Ok(products) => Ok(products),
        Err(reason) => {
            tracing::error!(%reason, "couldn't read PAGASA's thunderstorm advisories");

            if let Err(error) = cache::put(FAILURE_KEY, &reason, FAILURE_MEMORY_SECONDS.seconds()).await {
                tracing::warn!(%error, "couldn't remember the PAGASA failure");
            }

            Err(Unavailable(reason))
        }
    }
}

async fn fetch_products() -> Result<Vec<Product>, String> {
    let html = cache::remember(PAGE_KEY, 2.minutes(), async || {
        let response = client::get(VISAYAS_PAGE)
            .timeout(10.seconds())
            .retry(2, 500.milliseconds())
            .total_timeout(20.seconds())
            .await?;
        let html = response.text().into_owned();

        parse_page(&html)?;

        Ok(html)
    })
    .await
    .map_err(|error| error.to_string())?;

    parse_page(&html).map_err(|error| error.to_string())
}

/// Reads the Thunderstorm Watches and Advisories from a PAGASA regional forecast page, newest first.
pub fn parse_page(html: &str) -> Result<Vec<Product>, Error> {
    let text = plain_text(thunderstorms_section(html)?);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();

    let mut starts: Vec<usize> = (0..lines.len()).filter(|&index| is_header(lines[index])).collect();
    starts.push(lines.len());

    starts
        .windows(2)
        .map(|bounds| parse_product(&lines[bounds[0]..bounds[1]]))
        .collect()
}

fn thunderstorms_section(html: &str) -> Result<&str, Error> {
    let marker = html.find("id=\"thunderstorms\"").ok_or(Error::SectionNotFound)?;
    let after_marker = &html[marker..];
    let body = &after_marker[after_marker.find('>').ok_or(Error::SectionNotFound)? + 1..];

    Ok(body.find("class=\"tab-pane").map_or(body, |end| &body[..end]))
}

fn plain_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);

        let close = rest[open..].find('>').map_or(rest.len(), |offset| open + offset + 1);
        let tag = rest[open..close].to_ascii_lowercase();

        if tag.starts_with("<br") {
            text.push('\n');
        } else if tag.starts_with("<div") || tag.starts_with("</div") {
            text.push_str("\n\n");
        }

        rest = &rest[close..];
    }

    text.push_str(rest);

    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn is_header(line: &str) -> bool {
    line.starts_with("Thunderstorm Advisory") || line.starts_with("Thunderstorm Watch")
}

fn parse_product(block: &[&str]) -> Result<Product, Error> {
    let header = block[0];

    let issued_line = block.iter().find_map(|line| line.strip_prefix("Issued at "));
    let issued_at = issued_at(issued_line.ok_or_else(|| Error::IssueTime(header.to_owned()))?)?;

    let body: Vec<&str> = block[1..]
        .iter()
        .copied()
        .filter(|line| !line.starts_with("Issued at "))
        .collect();
    let paragraphs = paragraphs(&body);

    if header.starts_with("Thunderstorm Watch") {
        return parse_watch(issued_at, &paragraphs, header);
    }

    let number = advisory_number(header)?;
    let expected = statement(&paragraphs, "are expected over", "within")?;
    let experienced = statement(&paragraphs, "being experienced in", "persist within")?;

    if expected.is_none() && experienced.is_none() {
        return Err(Error::Forecast(header.to_owned()));
    }

    Ok(Product::Advisory(Advisory {
        number,
        issued_at,
        expected,
        experienced,
    }))
}

fn parse_watch(issued_at: Timestamp, paragraphs: &[String], header: &str) -> Result<Product, Error> {
    let statement =
        statement(paragraphs, "develop over", "within")?.ok_or_else(|| Error::Forecast(header.to_owned()))?;

    Ok(Product::Watch(Watch {
        issued_at,
        areas: statement.areas,
        horizon: statement.horizon,
    }))
}

fn advisory_number(header: &str) -> Result<u32, Error> {
    header
        .split_once("No.")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .ok_or_else(|| Error::AdvisoryNumber(header.to_owned()))
}

fn issued_at(text: &str) -> Result<Timestamp, Error> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let error = || Error::IssueTime(text.clone());

    civil::DateTime::strptime("%I:%M %p %d %B %Y", &text)
        .and_then(|local| local.to_zoned_datetime(TimeZone::fixed(PHILIPPINE_TIME)))
        .map(|zoned| zoned.timestamp())
        .map_err(|_| error())
}

fn paragraphs(lines: &[&str]) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current = String::new();

    for line in lines {
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(line);
        }
    }

    if !current.is_empty() {
        paragraphs.push(current);
    }

    paragraphs
}

/// Finds the paragraph containing `lead`, reads the areas between it and `horizon_marker`, and the duration after.
fn statement(paragraphs: &[String], lead: &str, horizon_marker: &str) -> Result<Option<Statement>, Error> {
    for paragraph in paragraphs {
        let lowered = paragraph.to_ascii_lowercase();

        let Some(lead_at) = lowered.find(lead) else {
            continue;
        };
        let areas_from = lead_at + lead.len();

        let marker_at = lowered[areas_from..]
            .find(horizon_marker)
            .map(|offset| areas_from + offset)
            .ok_or_else(|| Error::Horizon(paragraph.clone()))?;
        let horizon_text = &paragraph[marker_at + horizon_marker.len()..];

        let horizon = horizon(horizon_text).ok_or_else(|| Error::Horizon(horizon_text.to_owned()))?;

        return Ok(Some(Statement {
            areas: areas(&paragraph[areas_from..marker_at]),
            horizon,
        }));
    }

    Ok(None)
}

/// Reads areas written as `#Province(Muni, Muni and Muni)` or a bare `#Province`.
fn areas(segment: &str) -> Vec<Area> {
    let mut areas = Vec::new();
    let mut rest = segment;

    while let Some(hash) = rest.find('#') {
        rest = &rest[hash + 1..];

        let name_end = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
        let province = &rest[..name_end];
        rest = &rest[name_end..];

        let mut municipalities = Vec::new();
        if let Some(list) = rest.strip_prefix('(') {
            let close = list.find(')').unwrap_or(list.len());
            municipalities = municipality_list(&list[..close]);
            rest = &list[close..];
        }

        if !province.is_empty() {
            areas.push(Area {
                province: province.to_owned(),
                municipalities,
            });
        }
    }

    areas
}

fn municipality_list(list: &str) -> Vec<String> {
    list.replace(" and ", ",")
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Reads "30 minutes to an hour", "1 to 2 hours" or "12 hours", stopping at the first other word.
fn horizon(text: &str) -> Option<Horizon> {
    let mut pending: Vec<i64> = Vec::new();
    let mut minutes: Vec<i64> = Vec::new();

    for word in text.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase();

        match word.as_str() {
            "" | "the" | "next" | "to" => {}
            "a" | "an" => pending.push(1),
            digits if digits.chars().all(|c| c.is_ascii_digit()) => pending.push(digits.parse().ok()?),
            unit if unit.starts_with("minute") => minutes.append(&mut pending),
            unit if unit.starts_with("hour") => minutes.extend(pending.drain(..).map(|hours| hours * 60)),
            _ => break,
        }
    }

    Some(Horizon {
        min: SignedDuration::from_mins(*minutes.iter().min()?),
        max: SignedDuration::from_mins(*minutes.iter().max()?),
    })
}

/// Writes a timestamp as RFC 3339 in Philippine time to the whole second, such as `2026-12-06T13:52:00+08:00`.
pub fn serialize_local<S: Serializer>(timestamp: &Timestamp, serializer: S) -> Result<S::Ok, S::Error> {
    let whole_seconds = Timestamp::from_second(timestamp.as_second()).map_err(serde::ser::Error::custom)?;

    serializer.collect_str(&whole_seconds.display_with_offset(PHILIPPINE_TIME))
}

/// A clock time in Philippine time, such as `1:52 PM`.
pub fn clock(timestamp: Timestamp) -> String {
    timestamp
        .to_zoned_datetime(TimeZone::fixed(PHILIPPINE_TIME))
        .strftime("%-I:%M %p")
        .to_string()
}

/// The calendar date in Philippine time.
pub fn local_date(timestamp: Timestamp) -> civil::Date {
    timestamp.to_zoned_datetime(TimeZone::fixed(PHILIPPINE_TIME)).date()
}
