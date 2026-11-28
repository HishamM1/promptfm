use crate::{
    config::{Config, Paths},
    storage::{self, WrappedEntry},
};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::Write as _,
    path::{Path, PathBuf},
};

const WINDOW_SECONDS: i64 = 7 * 24 * 60 * 60;

#[derive(Debug, Serialize)]
pub struct WrappedTrack {
    pub song: String,
    pub artist: String,
}
#[derive(Debug, Serialize)]
pub struct WrappedReport {
    pub status: &'static str,
    pub period_start: i64,
    pub period_end: i64,
    pub recommendations: usize,
    pub unique_tracks: usize,
    pub tagged_sessions: usize,
    pub dominant_mood: Option<String>,
    pub top_artist: Option<String>,
    pub standout_track: Option<WrappedTrack>,
    pub output: Option<PathBuf>,
}

pub fn export(paths: &Paths, output: &Path, now: i64) -> Result<WrappedReport> {
    let config = Config::load(paths)?;
    let connection = storage::connect(paths)?;
    storage::expire(
        &connection,
        config.recommendations.retention_days,
        config.recommendations.duplicate_window_days,
        now,
    )?;
    let start = now.saturating_sub(WINDOW_SECONDS);
    let entries = storage::wrapped_entries(&connection, start, now)?;
    let mut report = summarize(&entries, start, now);
    if entries.is_empty() {
        return Ok(report);
    }
    let output = std::path::absolute(output).context("Cannot resolve Wrapped output path")?;
    let parent = output
        .parent()
        .context("Wrapped output has no parent directory")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("Cannot create Wrapped card in {}", parent.display()))?;
    temporary.write_all(render_svg(&report)?.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary
        .persist_noclobber(&output)
        .map_err(|error| error.error)
        .with_context(|| {
            format!(
                "Cannot create {}; Wrapped never replaces an existing file",
                output.display()
            )
        })?;
    report.output = Some(output);
    Ok(report)
}

fn summarize(entries: &[WrappedEntry], start: i64, end: i64) -> WrappedReport {
    let unique_tracks = entries
        .iter()
        .map(|entry| {
            (
                storage::normalized_identity(&entry.song),
                storage::normalized_identity(&entry.artist),
            )
        })
        .collect::<BTreeSet<_>>()
        .len();
    let tagged_sessions = entries
        .iter()
        .filter_map(|entry| entry.session_id.as_deref())
        .map(str::trim)
        .filter(|session| !session.is_empty())
        .collect::<BTreeSet<_>>()
        .len();
    WrappedReport {
        status: if entries.is_empty() {
            "empty"
        } else {
            "created"
        },
        period_start: start,
        period_end: end,
        recommendations: entries.len(),
        unique_tracks,
        tagged_sessions,
        dominant_mood: most_common(entries.iter().map(|entry| entry.mood.as_str())),
        top_artist: most_common(entries.iter().map(|entry| entry.artist.as_str())),
        standout_track: entries.first().map(|entry| WrappedTrack {
            song: clean_text(&entry.song),
            artist: clean_text(&entry.artist),
        }),
        output: None,
    }
}

fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut counts = BTreeMap::<String, (usize, usize, String)>::new();
    for (index, value) in values.enumerate() {
        let value = clean_text(value);
        if !value.is_empty() {
            let count = counts
                .entry(storage::normalized_identity(&value))
                .or_insert((0, index, value));
            count.0 += 1;
        }
    }
    counts
        .into_values()
        .max_by_key(|(count, first, _)| (*count, std::cmp::Reverse(*first)))
        .map(|(_, _, value)| value)
}

fn clean_text(text: &str) -> String {
    text.chars()
        .filter(|character| {
            !character.is_control()
                && !matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                && matches!(character, '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn xml_text(text: &str) -> String {
    clean_text(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn fitted_text(text: &str, x: u32, y: u32, size: u32, width: u32) -> String {
    let maximum = width / size * 2;
    let mut shortened: String = text.chars().take(maximum as usize).collect();
    if shortened != text {
        shortened.push('…');
    }
    let fitting = if shortened.chars().count() > (width / size) as usize {
        format!(" textLength=\"{width}\" lengthAdjust=\"spacingAndGlyphs\"")
    } else {
        String::new()
    };
    format!(
        "<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\"{fitting}>{}</text>",
        xml_text(&shortened)
    )
}

fn render_svg(report: &WrappedReport) -> Result<String> {
    let start = DateTime::<Utc>::from_timestamp(report.period_start, 0)
        .context("Wrapped period start is outside the supported date range")?;
    let end = DateTime::<Utc>::from_timestamp(report.period_end, 0)
        .context("Wrapped period end is outside the supported date range")?;
    let track = report
        .standout_track
        .as_ref()
        .context("Wrapped card requires a recommendation")?;
    let mood = report.dominant_mood.as_deref().unwrap_or("—");
    let artist = report.top_artist.as_deref().unwrap_or("—");
    let mut art = String::new();
    for index in 0..18 {
        write!(
            art,
            "<circle cx=\"890\" cy=\"370\" r=\"{}\" fill=\"none\" stroke=\"#9d7bff\" stroke-opacity=\".6\" stroke-width=\"2\"/>",
            52 + index * 12
        )?;
    }
    for index in 0..50 {
        let amplitude = 22 + (index * 37 + report.recommendations % 67) % 112;
        write!(
            art,
            "<path d=\"M{} {}v{}\" stroke=\"#c8ff00\" stroke-width=\"5\"/>",
            83 + index * 12,
            370 - amplitude,
            amplitude * 2
        )?;
    }
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="1200" viewBox="0 0 1200 1200" role="img" aria-labelledby="title description">
<title id="title">PromptFM weekly mix</title>
<desc id="description">A recap of locally stored song recommendations from the last seven days.</desc>
<defs><linearGradient id="label" x2="1" y2="1"><stop stop-color="#9d7bff"/><stop offset="1" stop-color="#ff694a"/></linearGradient><clipPath id="art"><rect x="56" y="220" width="1088" height="300" rx="16"/></clipPath></defs>
<rect width="1200" height="1200" fill="#08090b"/>
<rect x="32" y="32" width="1136" height="1136" rx="28" fill="#1b1526"/>
<g fill="#f5f5f0" font-family="Arial,Helvetica,sans-serif">
<path d="M59 70v14m7-21v28m7-20v12m7-16v20m7-14v9" stroke="#c8ff00" stroke-width="3"/>
<text x="104" y="86" fill="#c8ff00" font-size="24" font-weight="700">PROMPTFM / WEEKLY MIX</text>
<text x="56" y="133" fill="#aba4b8" font-size="21">{} — {} UTC · LAST 7 DAYS</text>
<text x="56" y="192" font-size="54" font-weight="700">YOUR WEEK, IN FREQUENCY.</text>
<g clip-path="url(#art)"><rect x="56" y="220" width="1088" height="300" fill="#2a203b"/>{art}<circle cx="890" cy="370" r="65" fill="url(#label)"/><circle cx="890" cy="370" r="11" fill="#1b1526"/></g>
<g fill="#aba4b8" font-size="20"><text x="56" y="568">RECOMMENDATIONS</text><text x="430" y="568">UNIQUE TRACKS</text><text x="800" y="568">TAGGED SESSIONS</text></g>
<g fill="#c8ff00" font-size="50" font-weight="700"><text x="56" y="630">{}</text><text x="430" y="630">{}</text><text x="800" y="630">{}</text></g>
<path d="M56 664h1088M56 798h1088M56 1051h1088" stroke="#51475e"/>
<g fill="#aba4b8" font-size="20"><text x="56" y="707">DOMINANT RECOMMENDATION MOOD</text><text x="620" y="707">TOP RECOMMENDED ARTIST</text></g>
{}{}</g>
<g fill="#f5f5f0" font-family="Arial,Helvetica,sans-serif"><text x="56" y="842" fill="#aba4b8" font-size="20">LATEST RECOMMENDATION</text>{}{}
<text x="56" y="985" fill="#aba4b8" font-size="21">Based on locally stored recommendations from the last 7 days.</text>
<text x="56" y="1019" fill="#aba4b8" font-size="21">Tagged sessions count only supplied session IDs.</text>
<text x="56" y="1115" font-size="22">YOUR CODE HAS A SOUNDTRACK.</text><text x="970" y="1115" fill="#c8ff00" font-size="28" font-weight="700">promptfm</text></g></svg>"##,
        start.format("%d %b %Y"),
        end.format("%d %b %Y"),
        report.recommendations,
        report.unique_tracks,
        report.tagged_sessions,
        fitted_text(mood, 56, 757, 32, 510),
        fitted_text(artist, 620, 757, 32, 500),
        fitted_text(&track.song, 56, 899, 42, 1088),
        fitted_text(&track.artist, 56, 944, 28, 1088),
    ))
}
