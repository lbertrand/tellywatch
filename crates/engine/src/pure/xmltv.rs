use std::collections::HashMap;
use std::io::{BufRead, BufReader, Cursor};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

use crate::pure::availability::uk_today_from_epoch_secs;
use crate::pure::daily_export::format_rfc3339;

/// Parsed `<channel>` metadata from an XMLTV feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XmltvChannel {
    pub id: String,
    pub display_names: Vec<String>,
}

/// Parsed and UK-canonicalized `<programme>` entry from an XMLTV feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XmltvProgramme {
    pub id: String,
    pub channel_id: String,
    pub channel_name: String,
    pub provider_id: String,
    pub title: String,
    pub normalized_title: String,
    pub sub_title: Option<String>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub start_utc: String,
    pub stop_utc: String,
    pub uk_air_date: String,
    pub uk_air_time: String,
    pub description: Option<String>,
}

/// Metadata recording the most recent UK XMLTV EPG sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpgSyncMetadata {
    pub source_url: String,
    pub last_synced_at: String,
    pub programme_count: u64,
}

/// Pure XMLTV parser for UK linear broadcast schedules (plain XML or `.xml.gz`).
pub struct XmltvParser;

impl XmltvParser {
    /// Parses an XMLTV payload from raw bytes (automatically decompressing gzip if `[0x1f, 0x8b]` is present).
    pub fn parse_bytes(bytes: &[u8]) -> Result<Vec<XmltvProgramme>, String> {
        if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            let decoder = GzDecoder::new(Cursor::new(bytes));
            Self::parse_reader(BufReader::new(decoder))
        } else {
            Self::parse_reader(BufReader::new(Cursor::new(bytes)))
        }
    }

    /// Parses an XMLTV stream from a `BufRead` source, filtering to recognized UK linear channels.
    pub fn parse_reader<R: BufRead>(mut reader: R) -> Result<Vec<XmltvProgramme>, String> {
        let mut raw = String::new();
        reader
            .read_to_string(&mut raw)
            .map_err(|e| format!("Failed to read XMLTV stream: {e}"))?;
        Self::parse_str(&raw)
    }

    /// Parses an XMLTV XML string into UK-canonicalized `XmltvProgramme` entries.
    pub fn parse_str(xml: &str) -> Result<Vec<XmltvProgramme>, String> {
        let mut channels: HashMap<String, XmltvChannel> = HashMap::new();
        let mut raw_programmes: Vec<RawProgramme> = Vec::new();

        let bytes = xml.as_bytes();
        let len = bytes.len();
        let mut i = 0;

        let mut in_channel: Option<XmltvChannel> = None;
        let mut in_programme: Option<RawProgramme> = None;
        let mut current_tag: Option<(String, String)> = None; // (tag_name, attr_system)
        let mut text_buf = String::new();

        while i < len {
            if bytes[i] == b'<' {
                // Flush accumulated text into current element if inside a leaf tag
                if let Some((ref tag, ref system)) = current_tag {
                    let decoded = decode_xml_entities(text_buf.trim());
                    if !decoded.is_empty() {
                        if let Some(ref mut ch) = in_channel {
                            if tag == "display-name" {
                                ch.display_names.push(decoded);
                            }
                        } else if let Some(ref mut prog) = in_programme {
                            match tag.as_str() {
                                "title" => {
                                    if prog.title.is_none() {
                                        prog.title = Some(decoded);
                                    }
                                }
                                "sub-title" => {
                                    if prog.sub_title.is_none() {
                                        prog.sub_title = Some(decoded);
                                    }
                                }
                                "desc" => {
                                    if prog.description.is_none() {
                                        prog.description = Some(decoded);
                                    }
                                }
                                "episode-num" => {
                                    prog.episode_nums.push((system.clone(), decoded));
                                }
                                _ => {}
                            }
                        }
                    }
                    text_buf.clear();
                }

                // Comment <!-- ... -->
                if xml[i..].starts_with("<!--") {
                    if let Some(end) = xml[i + 4..].find("-->") {
                        i += 4 + end + 3;
                        continue;
                    } else {
                        break;
                    }
                }

                // CDATA <![CDATA[ ... ]]>
                if xml[i..].starts_with("<![CDATA[") {
                    if let Some(end) = xml[i + 9..].find("]]>") {
                        if current_tag.is_some() {
                            text_buf.push_str(&xml[i + 9..i + 9 + end]);
                        }
                        i += 9 + end + 3;
                        continue;
                    } else {
                        break;
                    }
                }

                // Processing instruction <?...?> or <!DOCTYPE ...>
                if xml[i..].starts_with("<?") || xml[i..].starts_with("<!") {
                    if let Some(end) = xml[i..].find('>') {
                        i += end + 1;
                        continue;
                    } else {
                        break;
                    }
                }

                let Some(close_rel) = find_tag_end(&xml[i + 1..]) else {
                    break;
                };
                let tag_inner = xml[i + 1..i + 1 + close_rel].trim();
                i += 1 + close_rel + 1;

                if tag_inner.is_empty() {
                    continue;
                }

                if let Some(closing) = tag_inner.strip_prefix('/') {
                    let tag_name = closing.trim().to_ascii_lowercase();
                    if current_tag.as_ref().is_some_and(|(t, _)| t == &tag_name) {
                        current_tag = None;
                        text_buf.clear();
                    }
                    if tag_name == "channel" {
                        if let Some(ch) = in_channel.take() {
                            channels.insert(ch.id.clone(), ch);
                        }
                    } else if tag_name == "programme" {
                        if let Some(prog) = in_programme.take() {
                            raw_programmes.push(prog);
                        }
                    }
                } else {
                    let self_closing = tag_inner.ends_with('/');
                    let inner_clean = tag_inner.trim_end_matches('/').trim();
                    let (tag_name, attrs) = split_tag_and_attrs(inner_clean);
                    let tag_lower = tag_name.to_ascii_lowercase();

                    if !self_closing {
                        match tag_lower.as_str() {
                            "channel" => {
                                let id = get_attr(attrs, "id").unwrap_or_default();
                                in_channel = Some(XmltvChannel {
                                    id,
                                    display_names: Vec::new(),
                                });
                            }
                            "programme" => {
                                in_programme = Some(RawProgramme {
                                    channel_id: get_attr(attrs, "channel").unwrap_or_default(),
                                    start_raw: get_attr(attrs, "start").unwrap_or_default(),
                                    stop_raw: get_attr(attrs, "stop").unwrap_or_default(),
                                    title: None,
                                    sub_title: None,
                                    description: None,
                                    episode_nums: Vec::new(),
                                });
                            }
                            "display-name" | "title" | "sub-title" | "desc" | "episode-num" => {
                                let system = get_attr(attrs, "system").unwrap_or_default();
                                current_tag = Some((tag_lower, system));
                                text_buf.clear();
                            }
                            _ => {}
                        }
                    }
                }
            } else if current_tag.is_some() {
                if let Some(next_lt) = xml[i..].find('<') {
                    text_buf.push_str(&xml[i..i + next_lt]);
                    i += next_lt;
                } else {
                    text_buf.push_str(&xml[i..]);
                    break;
                }
            } else if let Some(next_lt) = xml[i..].find('<') {
                i += next_lt;
            } else {
                break;
            }
        }

        let mut out = Vec::new();
        for raw in raw_programmes {
            let Some(title) = raw
                .title
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
            else {
                continue;
            };
            let display_names = channels
                .get(&raw.channel_id)
                .map(|c| c.display_names.as_slice())
                .unwrap_or(&[]);
            let Some((channel_name, provider_id)) =
                canonicalize_uk_epg_channel(&raw.channel_id, display_names)
            else {
                continue;
            };
            let Some((start_utc, uk_air_date, uk_air_time)) = parse_xmltv_timestamp(&raw.start_raw)
            else {
                continue;
            };
            let stop_utc = parse_xmltv_timestamp(&raw.stop_raw)
                .map(|(utc, _, _)| utc)
                .unwrap_or_else(|| start_utc.clone());

            let (season_number, episode_number) = resolve_episode_numbers(&raw.episode_nums);
            let normalized_title = normalize_epg_title(&title);
            let id = format!("epg:{}:{}:{}", raw.channel_id, start_utc, normalized_title);

            out.push(XmltvProgramme {
                id,
                channel_id: raw.channel_id,
                channel_name,
                provider_id,
                title,
                normalized_title,
                sub_title: raw.sub_title,
                season_number,
                episode_number,
                start_utc,
                stop_utc,
                uk_air_date,
                uk_air_time,
                description: raw.description,
            });
        }

        Ok(out)
    }
}

#[derive(Debug)]
struct RawProgramme {
    channel_id: String,
    start_raw: String,
    stop_raw: String,
    title: Option<String>,
    sub_title: Option<String>,
    description: Option<String>,
    episode_nums: Vec<(String, String)>,
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, b) in s.bytes().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

fn split_tag_and_attrs(inner: &str) -> (&str, &str) {
    match inner.find(char::is_whitespace) {
        Some(pos) => (&inner[..pos], inner[pos..].trim()),
        None => (inner, ""),
    }
}

fn get_attr(attrs: &str, key: &str) -> Option<String> {
    let bytes = attrs.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start_k = i;
        while i < len && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name = &attrs[start_k..i];
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let start_v = i;
                while i < len && bytes[i] != q {
                    i += 1;
                }
                let val = &attrs[start_v..i];
                if i < len {
                    i += 1;
                }
                if name.eq_ignore_ascii_case(key) {
                    return Some(decode_xml_entities(val));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            let replaced = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = replaced {
                out.push(ch);
                rest = &after[semi + 1..];
            } else {
                out.push('&');
                rest = after;
            }
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Maps an XMLTV channel ID and display names to a canonical `(channel_name, provider_id)`.
/// Returns `None` for `+1` timeshift channels or non-UK/unrecognized channels.
pub fn canonicalize_uk_epg_channel(
    channel_id: &str,
    display_names: &[String],
) -> Option<(String, String)> {
    let mut candidates: Vec<&str> = display_names.iter().map(String::as_str).collect();
    candidates.push(channel_id);

    for raw in &candidates {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.contains("+1") || lower.contains("plus 1") || lower.contains("plus1") {
            return None;
        }
    }

    for raw in candidates {
        let clean = raw
            .trim()
            .to_ascii_lowercase()
            .replace(".uk", "")
            .replace(".co", "")
            .replace(['_', '.'], " ");
        let normalized = clean
            .split_whitespace()
            .filter(|tok| !matches!(*tok, "hd" | "uhd" | "sd" | "uk"))
            .collect::<Vec<_>>()
            .join(" ");

        if normalized == "sky one" || normalized == "sky1" || normalized == "sky 1" {
            return Some(("Sky One".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky showcase" {
            return Some(("Sky Showcase".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky max" {
            return Some(("Sky Max".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky atlantic" {
            return Some(("Sky Atlantic".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky witness" {
            return Some(("Sky Witness".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky comedy" {
            return Some(("Sky Comedy".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky sci-fi" || normalized == "sky scifi" || normalized == "sky sci fi" {
            return Some(("Sky Sci-Fi".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky crime" {
            return Some(("Sky Crime".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky documentaries" {
            return Some(("Sky Documentaries".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky arts" {
            return Some(("Sky Arts".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky mix" {
            return Some(("Sky Mix".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky history" {
            return Some(("Sky History".to_string(), "sky_tv".to_string()));
        }
        if normalized == "sky nature" {
            return Some(("Sky Nature".to_string(), "sky_tv".to_string()));
        }
        if normalized == "u&alibi" || normalized == "alibi" {
            return Some(("U&Alibi".to_string(), "sky_tv".to_string()));
        }
        if normalized == "u&gold" {
            return Some(("U&GOLD".to_string(), "sky_tv".to_string()));
        }
        if normalized == "u&dave" || normalized == "dave" {
            return Some(("U&Dave".to_string(), "uktv_play".to_string()));
        }
        if normalized == "u&w" {
            return Some(("U&W".to_string(), "uktv_play".to_string()));
        }
        if normalized == "u&yesterday" || normalized == "yesterday" {
            return Some(("U&Yesterday".to_string(), "uktv_play".to_string()));
        }
        if normalized == "u&drama" || normalized == "drama" {
            return Some(("U&Drama".to_string(), "uktv_play".to_string()));
        }
        if normalized == "u&eden" || normalized == "eden" {
            return Some(("U&Eden".to_string(), "uktv_play".to_string()));
        }
        if normalized == "bbc one" || normalized == "bbc1" || normalized.starts_with("bbc one ") {
            return Some(("BBC One".to_string(), "bbc_iplayer".to_string()));
        }
        if normalized == "bbc two" || normalized == "bbc2" || normalized.starts_with("bbc two ") {
            return Some(("BBC Two".to_string(), "bbc_iplayer".to_string()));
        }
        if normalized == "bbc three" || normalized == "bbc3" {
            return Some(("BBC Three".to_string(), "bbc_iplayer".to_string()));
        }
        if normalized == "bbc four" || normalized == "bbc4" {
            return Some(("BBC Four".to_string(), "bbc_iplayer".to_string()));
        }
        if normalized == "itv1"
            || normalized == "itv 1"
            || normalized == "itv"
            || normalized == "itv1 london"
        {
            return Some(("ITV1".to_string(), "itvx".to_string()));
        }
        if normalized == "itv2" || normalized == "itv 2" {
            return Some(("ITV2".to_string(), "itvx".to_string()));
        }
        if normalized == "itv3" || normalized == "itv 3" {
            return Some(("ITV3".to_string(), "itvx".to_string()));
        }
        if normalized == "itv4" || normalized == "itv 4" {
            return Some(("ITV4".to_string(), "itvx".to_string()));
        }
        if normalized == "channel 4" || normalized == "channel4" || normalized == "c4" {
            return Some(("Channel 4".to_string(), "channel4".to_string()));
        }
        if normalized == "e4" {
            return Some(("E4".to_string(), "channel4".to_string()));
        }
        if normalized == "more4" || normalized == "more 4" {
            return Some(("More4".to_string(), "channel4".to_string()));
        }
        if normalized == "channel 5" || normalized == "channel5" || normalized == "5" {
            return Some(("Channel 5".to_string(), "channel5".to_string()));
        }
        if normalized == "5star" || normalized == "5 star" {
            return Some(("5STAR".to_string(), "channel5".to_string()));
        }
        if normalized == "5usa" || normalized == "5 usa" {
            return Some(("5USA".to_string(), "channel5".to_string()));
        }
        if normalized == "5action" || normalized == "5 action" {
            return Some(("5Action".to_string(), "channel5".to_string()));
        }
        if normalized == "5drama" || normalized == "5 drama" {
            return Some(("5Drama".to_string(), "channel5".to_string()));
        }
        if normalized == "5select" || normalized == "5 select" {
            return Some(("5Select".to_string(), "channel5".to_string()));
        }
    }

    None
}

/// Parses an XMLTV timestamp (`YYYYMMDDHHMMSS +0000` or `YYYYMMDDHHMMSS ±HHMM`) into
/// `(start_utc_rfc3339, uk_air_date, uk_air_time)`.
pub fn parse_xmltv_timestamp(raw: &str) -> Option<(String, String, String)> {
    let trimmed = raw.trim();
    if trimmed.len() < 14 {
        return None;
    }
    let dt = &trimmed[..14];
    if !dt.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i64 = dt[0..4].parse().ok()?;
    let month: u32 = dt[4..6].parse().ok()?;
    let day: u32 = dt[6..8].parse().ok()?;
    let hour: u64 = dt[8..10].parse().ok()?;
    let minute: u64 = dt[10..12].parse().ok()?;
    let second: u64 = dt[12..14].parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }

    let offset_secs: i64 = {
        let rest = trimmed[14..].trim();
        if rest.is_empty() || rest == "Z" || rest == "UTC" {
            0
        } else if (rest.starts_with('+') || rest.starts_with('-')) && rest.len() >= 5 {
            let sign: i64 = if rest.starts_with('-') { -1 } else { 1 };
            let digits: String = rest[1..]
                .chars()
                .filter(|c| c.is_ascii_digit())
                .take(4)
                .collect();
            if digits.len() == 4 {
                let oh: i64 = digits[0..2].parse().ok()?;
                let om: i64 = digits[2..4].parse().ok()?;
                sign * (oh * 3_600 + om * 60)
            } else {
                0
            }
        } else {
            0
        }
    };

    let days = days_from_civil(year, month, day);
    let local_epoch =
        days * 86_400 + (hour as i64) * 3_600 + (minute as i64) * 60 + (second as i64);
    let utc_epoch = (local_epoch - offset_secs).max(0) as u64;

    let start_utc = format_rfc3339(utc_epoch);
    let uk_air_date = uk_today_from_epoch_secs(utc_epoch);
    let uk_secs = uk_local_epoch_secs(utc_epoch);
    let uk_tod = uk_secs % 86_400;
    let uk_hour = uk_tod / 3_600;
    let uk_min = (uk_tod % 3_600) / 60;
    let uk_air_time = format!("{uk_hour:02}:{uk_min:02}");

    Some((start_utc, uk_air_date, uk_air_time))
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn uk_local_epoch_secs(utc_secs: u64) -> u64 {
    let (year, _, _) = civil_from_days((utc_secs / 86_400) as i64);
    let march31 = days_from_civil(year, 3, 31);
    let bst_start = ((march31 - (march31 + 4).rem_euclid(7)) as u64) * 86_400 + 3_600;
    let oct31 = days_from_civil(year, 10, 31);
    let bst_end = ((oct31 - (oct31 + 4).rem_euclid(7)) as u64) * 86_400 + 3_600;
    if utc_secs >= bst_start && utc_secs < bst_end {
        utc_secs + 3_600
    } else {
        utc_secs
    }
}

fn resolve_episode_numbers(entries: &[(String, String)]) -> (Option<u32>, Option<u32>) {
    let mut best: (Option<u32>, Option<u32>) = (None, None);
    // Prefer xmltv_ns when present
    for (system, raw) in entries {
        if system.eq_ignore_ascii_case("xmltv_ns") {
            let parsed = parse_episode_num(system, raw);
            if parsed.0.is_some() && parsed.1.is_some() {
                return parsed;
            }
            if best.0.is_none() {
                best = parsed;
            }
        }
    }
    for (system, raw) in entries {
        let parsed = parse_episode_num(system, raw);
        if parsed.0.is_some() && parsed.1.is_some() {
            return parsed;
        }
        if best.0.is_none() && best.1.is_none() {
            best = parsed;
        }
    }
    best
}

/// Parses an XMLTV `<episode-num>` value (`xmltv_ns` 0-indexed or `onscreen` 1-indexed).
pub fn parse_episode_num(system: &str, raw: &str) -> (Option<u32>, Option<u32>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }

    if system.eq_ignore_ascii_case("xmltv_ns") {
        let mut parts = trimmed.split('.');
        let season = parts
            .next()
            .and_then(|p| p.split('/').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| s.parse::<u32>().ok())
            .map(|n| n + 1);
        let episode = parts
            .next()
            .and_then(|p| p.split('/').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| s.parse::<u32>().ok())
            .map(|n| n + 1);
        return (season, episode);
    }

    let lower = trimmed.to_ascii_lowercase();

    // Match S01E03, S1 E3, S1:E3
    if let Some(s_idx) = lower.find('s') {
        let after_s = &lower[s_idx + 1..];
        let s_digits: String = after_s.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !s_digits.is_empty() {
            let rest = after_s[s_digits.len()..].trim_start_matches([':', ' ', '-', '.']);
            if let Some(after_e) = rest.strip_prefix('e') {
                let after_e = after_e.trim_start();
                let e_digits: String = after_e.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !e_digits.is_empty() {
                    if let (Ok(s), Ok(e)) = (s_digits.parse::<u32>(), e_digits.parse::<u32>()) {
                        return (Some(s), Some(e));
                    }
                }
            }
        }
    }

    // Match "1x04"
    if let Some(x_idx) = lower.find('x') {
        let before = lower[..x_idx].trim();
        let after = lower[x_idx + 1..].trim();
        let s_digits: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let s_digits: String = s_digits.chars().rev().collect();
        let e_digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !s_digits.is_empty() && !e_digits.is_empty() {
            if let (Ok(s), Ok(e)) = (s_digits.parse::<u32>(), e_digits.parse::<u32>()) {
                return (Some(s), Some(e));
            }
        }
    }

    // Match "Series 1, Episode 3" / "Season 2 Episode 5"
    let mut numbers = Vec::new();
    let mut cur = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u32>() {
                numbers.push(n);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(n) = cur.parse::<u32>() {
            numbers.push(n);
        }
    }

    if (lower.contains("series") || lower.contains("season"))
        && (lower.contains("episode") || lower.contains("ep"))
        && numbers.len() >= 2
    {
        return (Some(numbers[0]), Some(numbers[1]));
    }
    if (lower.contains("episode") || lower.starts_with("ep")) && numbers.len() == 1 {
        return (None, Some(numbers[0]));
    }

    (None, None)
}

/// Strips EPG prefixes (`"New: "`, `"NEW: "`, `"All New: "`, `"Brand New: "`,
/// `"Premiere: "`, `"**Visually Signed**"`, `"Visually Signed:"`) and trailing
/// `(YYYY)` or accessibility tags (`(BSL)`, `(AD)`, `(S)`, `(SL)`, `(R)`, `(T)`)
/// while preserving punctuation and country tags like `(US)` so `LOWER(TRIM(...))`
/// can hit SQLite title indexes.
pub fn strip_epg_title_prefixes(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    loop {
        let lower = s.to_ascii_lowercase();
        let stripped = if lower.starts_with("all new:") {
            Some(s["all new:".len()..].trim().to_string())
        } else if lower.starts_with("brand new:") {
            Some(s["brand new:".len()..].trim().to_string())
        } else if lower.starts_with("new:") {
            Some(s["new:".len()..].trim().to_string())
        } else if lower.starts_with("premiere:") {
            Some(s["premiere:".len()..].trim().to_string())
        } else if lower.starts_with("**visually signed**") {
            Some(s["**visually signed**".len()..].trim().to_string())
        } else if lower.starts_with("visually signed:") {
            Some(s["visually signed:".len()..].trim().to_string())
        } else {
            None
        };
        match stripped {
            Some(next) => s = next,
            None => break,
        }
    }

    // Strip trailing (YYYY) and accessibility/broadcast tags like (BSL), (AD), (S)
    loop {
        let trimmed = s.trim();
        let Some(open) = trimmed.rfind('(') else {
            break;
        };
        if !trimmed.ends_with(')') {
            break;
        }
        let inside = trimmed[open + 1..trimmed.len() - 1].trim();
        let is_year = inside.len() == 4 && inside.bytes().all(|b| b.is_ascii_digit());
        let is_tag = matches!(
            inside.to_ascii_lowercase().as_str(),
            "bsl" | "ad" | "s" | "sl" | "r" | "t"
        );
        if is_year || is_tag {
            s = trimmed[..open].trim().to_string();
        } else {
            break;
        }
    }

    s
}

/// Normalizes a show title for EPG matching:
/// - Strips EPG prefixes (`"New: "`, `"NEW: "`, `"All New: "`, `"Premiere: "`)
/// - Strips trailing `(YYYY)` year suffix
/// - Removes `.` and `'` so `"S.W.A.T. Exiles"` == `"SWAT Exiles"`
/// - Converts `&` to `" and "` and other punctuation to spaces, lowercases, and collapses whitespace.
pub fn normalize_epg_title(raw: &str) -> String {
    let s = strip_epg_title_prefixes(raw);

    let mut cleaned = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if ch == '.' || ch == '\'' || ch == '’' {
            continue;
        } else if ch == '&' {
            cleaned.push_str(" and ");
        } else if ch.is_ascii_alphanumeric() {
            cleaned.push(ch.to_ascii_lowercase());
        } else {
            cleaned.push(' ');
        }
    }

    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strips a single leading English article (`"the "`, `"a "`, `"an "`) from a normalized title.
pub fn strip_leading_article(s: &str) -> &str {
    for prefix in ["the ", "a ", "an "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest;
        }
    }
    s
}

/// Returns all normalized EPG lookup keys equivalent to `title` under `epg_titles_match`
/// so SQLite `normalized_title IN (...)` queries run in O(1) via `idx_epg_programmes_norm_title`.
pub fn epg_lookup_keys(title: &str) -> Vec<String> {
    let norm = normalize_epg_title(title);
    if norm.is_empty() {
        return Vec::new();
    }
    let mut keys = vec![norm.clone()];
    let stripped = strip_leading_article(&norm);
    if stripped != norm && !stripped.is_empty() {
        keys.push(stripped.to_string());
    } else if !norm.starts_with("the ") && !norm.starts_with("a ") && !norm.starts_with("an ") {
        keys.push(format!("the {norm}"));
        keys.push(format!("a {norm}"));
        keys.push(format!("an {norm}"));
    }
    keys
}

/// Checks whether a catalog show title and an EPG programme title match.
/// Requires exact normalized equality (or leading-article-stripped equality);
/// does not use edit-distance fuzzy matching to avoid false collisions like "The Trap" vs "The Trip".
pub fn epg_titles_match(show_title: &str, epg_title: &str) -> bool {
    let norm_show = normalize_epg_title(show_title);
    let norm_epg = normalize_epg_title(epg_title);
    if norm_show.is_empty() || norm_epg.is_empty() {
        return false;
    }
    if norm_show == norm_epg {
        return true;
    }
    let s1 = strip_leading_article(&norm_show);
    let s2 = strip_leading_article(&norm_epg);
    !s1.is_empty() && s1 == s2
}

fn normalize_synopsis_text(raw: &str) -> String {
    let mut s = raw.to_ascii_lowercase();
    for marker in [
        "[s]",
        "[ad]",
        "new and exclusive.",
        "new and exclusive",
        "strong language and distressing scenes.",
        "strong language and distressing scenes",
        "strong language",
        "distressing scenes",
        "flashing images",
        "adult humour",
        "adult humor",
    ] {
        s = s.replace(marker, " ");
    }

    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == '\'' || ch == '’' {
            continue;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_synopsis_stopword(tok: &str) -> bool {
    matches!(
        tok,
        "the"
            | "and"
            | "for"
            | "are"
            | "but"
            | "not"
            | "you"
            | "all"
            | "can"
            | "her"
            | "was"
            | "one"
            | "our"
            | "out"
            | "his"
            | "has"
            | "had"
            | "who"
            | "she"
            | "him"
            | "its"
            | "when"
            | "with"
            | "from"
            | "that"
            | "this"
            | "into"
            | "their"
            | "about"
            | "after"
            | "while"
            | "where"
            | "they"
            | "them"
            | "have"
            | "been"
            | "will"
            | "what"
            | "more"
            | "some"
            | "over"
            | "back"
            | "find"
            | "finds"
            | "must"
            | "help"
            | "helps"
            | "make"
            | "makes"
            | "take"
            | "takes"
            | "team"
            | "case"
            | "murder"
            | "death"
            | "episode"
            | "series"
            | "season"
            | "strong"
            | "language"
            | "scenes"
            | "distressing"
            | "violence"
            | "contains"
            | "adult"
            | "new"
            | "exclusive"
    )
}

fn extract_meaningful_tokens<'a>(
    norm_text: &'a str,
    title_tokens: &std::collections::HashSet<String>,
) -> std::collections::HashSet<&'a str> {
    norm_text
        .split_whitespace()
        .filter(|tok| tok.len() >= 3 && !is_synopsis_stopword(tok) && !title_tokens.contains(*tok))
        .collect()
}

/// Matches an EPG programme description (`<desc>`) against candidate episode overviews
/// `[(season_number, episode_number, overview)]`.
///
/// Returns `Some((season_number, episode_number))` only when a single episode has a
/// strictly highest qualifying match score; returns `None` on ties or insufficient overlap.
pub fn match_epg_description_to_episode(
    epg_desc: &str,
    show_title: Option<&str>,
    episodes: &[(u32, u32, &str)],
) -> Option<(u32, u32)> {
    let norm_desc = normalize_synopsis_text(epg_desc);
    if norm_desc.len() < 15 {
        return None;
    }

    let title_tokens: std::collections::HashSet<String> = show_title
        .map(normalize_synopsis_text)
        .map(|t| t.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();

    let desc_tokens = extract_meaningful_tokens(&norm_desc, &title_tokens);
    if desc_tokens.is_empty() {
        return None;
    }

    let mut best: Option<((u32, u32), usize)> = None;
    let mut second_best_score: usize = 0;

    for &(season_num, episode_num, overview) in episodes {
        let norm_ov = normalize_synopsis_text(overview);
        if norm_ov.len() < 15 {
            continue;
        }
        let ov_tokens = extract_meaningful_tokens(&norm_ov, &title_tokens);
        if ov_tokens.is_empty() {
            continue;
        }

        let shared = desc_tokens.intersection(&ov_tokens).count();
        let min_len = desc_tokens.len().min(ov_tokens.len());
        let qualifies = shared >= 4 || (shared >= 3 && min_len > 0 && shared * 100 >= min_len * 35);
        if !qualifies {
            continue;
        }

        let substring_bonus = if (norm_desc.len() >= 25 && norm_ov.contains(&norm_desc))
            || (norm_ov.len() >= 25 && norm_desc.contains(&norm_ov))
        {
            1_000
        } else {
            0
        };
        let score = substring_bonus + shared * 100 + (shared * 100) / min_len.max(1);

        match best {
            Some((_, best_score)) if score > best_score => {
                second_best_score = best_score;
                best = Some(((season_num, episode_num), score));
            }
            Some((_, _)) => {
                if score > second_best_score {
                    second_best_score = score;
                }
            }
            None => {
                best = Some(((season_num, episode_num), score));
            }
        }
    }

    match best {
        Some((ep, best_score)) if best_score > second_best_score => Some(ep),
        _ => None,
    }
}

fn normalize_episode_title_for_match(raw: &str) -> String {
    let mut s = raw.to_ascii_lowercase();
    for (pat, repl) in [
        ("(1)", " part 1 "),
        ("(2)", " part 2 "),
        ("(3)", " part 3 "),
        ("(4)", " part 4 "),
    ] {
        s = s.replace(pat, repl);
    }

    let mut cleaned = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '\'' | '’' | '"') {
            continue;
        } else if ch.is_ascii_alphanumeric() {
            cleaned.push(ch);
        } else {
            cleaned.push(' ');
        }
    }

    let raw_tokens: Vec<&str> = cleaned.split_whitespace().collect();
    let mut normalized_tokens: Vec<&str> = Vec::with_capacity(raw_tokens.len());
    let mut i = 0;
    while i < raw_tokens.len() {
        if raw_tokens[i] == "part" && i + 1 < raw_tokens.len() {
            let mapped = match raw_tokens[i + 1] {
                "one" => Some("1"),
                "two" => Some("2"),
                "three" => Some("3"),
                "four" => Some("4"),
                _ => None,
            };
            if let Some(num) = mapped {
                normalized_tokens.push("part");
                normalized_tokens.push(num);
                i += 2;
                continue;
            }
        }
        normalized_tokens.push(raw_tokens[i]);
        i += 1;
    }

    normalized_tokens.join(" ")
}

/// Extracts leading `"<Episode Title>: <Synopsis>"` prefixes from an EPG programme
/// description (`<desc>`) and matches against candidate `(season_number, episode_number, name)`
/// tuples when the normalized episode title matches a single episode uniquely.
pub fn match_epg_description_title_to_episode(
    epg_desc: &str,
    episodes: &[(u32, u32, &str)],
) -> Option<(u32, u32)> {
    let trimmed = epg_desc.trim();
    if trimmed.is_empty() || episodes.is_empty() {
        return None;
    }

    let mut prefixes: Vec<&str> = Vec::new();
    let mut search_from = 0usize;
    while prefixes.len() < 3 {
        let Some(rel_idx) = trimmed[search_from..].find(": ") else {
            break;
        };
        let split_at = search_from + rel_idx;
        if split_at > 100 {
            break;
        }
        let candidate = trimmed[..split_at].trim();
        if !candidate.is_empty() {
            prefixes.push(candidate);
        }
        search_from = split_at + 2;
    }

    if prefixes.is_empty() {
        return None;
    }

    // Try longest prefix first (e.g. "Maigret Comes Home: Part 1" before "Maigret Comes Home").
    prefixes.reverse();

    for prefix in prefixes {
        let norm_prefix = normalize_episode_title_for_match(prefix);
        if norm_prefix.len() < 4
            || norm_prefix.starts_with("episode ")
            || matches!(
                norm_prefix.as_str(),
                "tba" | "pilot" | "new" | "new and exclusive" | "repeat"
            )
        {
            continue;
        }

        let matches: Vec<(u32, u32)> = episodes
            .iter()
            .filter(|(_, _, name)| normalize_episode_title_for_match(name) == norm_prefix)
            .map(|(s, e, _)| (*s, *e))
            .collect();
        if matches.len() == 1 {
            return Some(matches[0]);
        }
    }

    None
}

#[derive(Debug, Clone)]
struct IndexedSynopsis {
    season: u32,
    episode: u32,
    norm_overview: String,
    token_count: usize,
}

/// Pre-indexed episode matcher for a single show, allowing many unnumbered EPG
/// airings to be matched against the show's episodes in O(matching tokens) time
/// instead of re-normalizing and re-tokenizing every episode on every airing.
#[derive(Debug, Clone)]
pub struct ShowEpisodeMatcher {
    title_tokens: std::collections::HashSet<String>,
    by_lower_name: std::collections::HashMap<String, Option<(u32, u32)>>,
    by_norm_title: std::collections::HashMap<String, Option<(u32, u32)>>,
    synopses: Vec<IndexedSynopsis>,
    token_postings: std::collections::HashMap<String, Vec<usize>>,
}

impl ShowEpisodeMatcher {
    /// Builds a pre-indexed matcher for `episodes` (`(season, episode, name, overview)`).
    pub fn new<'a>(
        show_title: Option<&str>,
        episodes: impl IntoIterator<Item = (u32, u32, &'a str, Option<&'a str>)>,
    ) -> Self {
        let title_tokens: std::collections::HashSet<String> = show_title
            .map(normalize_synopsis_text)
            .map(|t| t.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();

        let mut by_lower_name: std::collections::HashMap<String, Option<(u32, u32)>> =
            std::collections::HashMap::new();
        let mut by_norm_title: std::collections::HashMap<String, Option<(u32, u32)>> =
            std::collections::HashMap::new();
        let mut synopses: Vec<IndexedSynopsis> = Vec::new();
        let mut token_postings: std::collections::HashMap<String, Vec<usize>> =
            std::collections::HashMap::new();

        for (season, episode, name, overview) in episodes {
            let lower_name = name.trim().to_ascii_lowercase();
            if !lower_name.is_empty() {
                by_lower_name
                    .entry(lower_name)
                    .and_modify(|existing| *existing = None)
                    .or_insert(Some((season, episode)));
            }

            let norm_title = normalize_episode_title_for_match(name);
            if !norm_title.is_empty() {
                by_norm_title
                    .entry(norm_title)
                    .and_modify(|existing| *existing = None)
                    .or_insert(Some((season, episode)));
            }

            if let Some(ov) = overview.map(str::trim).filter(|t| !t.is_empty()) {
                let norm_overview = normalize_synopsis_text(ov);
                if norm_overview.len() >= 15 {
                    let tokens = extract_meaningful_tokens(&norm_overview, &title_tokens);
                    if !tokens.is_empty() {
                        let idx = synopses.len();
                        let token_count = tokens.len();
                        for tok in tokens {
                            token_postings.entry(tok.to_string()).or_default().push(idx);
                        }
                        synopses.push(IndexedSynopsis {
                            season,
                            episode,
                            norm_overview,
                            token_count,
                        });
                    }
                }
            }
        }

        Self {
            title_tokens,
            by_lower_name,
            by_norm_title,
            synopses,
            token_postings,
        }
    }

    /// Matches an EPG `<sub-title>` against unique episode names.
    pub fn match_subtitle(&self, sub_title: &str) -> Option<(u32, u32)> {
        let norm_sub = sub_title.trim().to_ascii_lowercase();
        if norm_sub.is_empty()
            || norm_sub.starts_with("episode ")
            || norm_sub == "tba"
            || norm_sub == "pilot"
        {
            return None;
        }
        self.by_lower_name.get(&norm_sub).copied().flatten()
    }

    /// Matches leading `"<Episode Title>: <Synopsis>"` prefixes from an EPG `<desc>`.
    pub fn match_description_title(&self, epg_desc: &str) -> Option<(u32, u32)> {
        let trimmed = epg_desc.trim();
        if trimmed.is_empty() || self.by_norm_title.is_empty() {
            return None;
        }

        let mut prefixes: Vec<&str> = Vec::new();
        let mut search_from = 0usize;
        while prefixes.len() < 3 {
            let Some(rel_idx) = trimmed[search_from..].find(": ") else {
                break;
            };
            let split_at = search_from + rel_idx;
            if split_at > 100 {
                break;
            }
            let candidate = trimmed[..split_at].trim();
            if !candidate.is_empty() {
                prefixes.push(candidate);
            }
            search_from = split_at + 2;
        }

        if prefixes.is_empty() {
            return None;
        }

        prefixes.reverse();

        for prefix in prefixes {
            let norm_prefix = normalize_episode_title_for_match(prefix);
            if norm_prefix.len() < 4
                || norm_prefix.starts_with("episode ")
                || matches!(
                    norm_prefix.as_str(),
                    "tba" | "pilot" | "new" | "new and exclusive" | "repeat"
                )
            {
                continue;
            }

            if let Some(matched) = self.by_norm_title.get(&norm_prefix).copied().flatten() {
                return Some(matched);
            }
        }

        None
    }

    /// Matches an EPG `<desc>` against pre-indexed episode overviews using token postings.
    pub fn match_description(&self, epg_desc: &str) -> Option<(u32, u32)> {
        if self.synopses.is_empty() {
            return None;
        }

        let norm_desc = normalize_synopsis_text(epg_desc);
        if norm_desc.len() < 15 {
            return None;
        }

        let desc_tokens = extract_meaningful_tokens(&norm_desc, &self.title_tokens);
        if desc_tokens.is_empty() {
            return None;
        }

        let mut shared_counts: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        for tok in &desc_tokens {
            if let Some(postings) = self.token_postings.get(*tok) {
                for &idx in postings {
                    *shared_counts.entry(idx).or_insert(0) += 1;
                }
            }
        }

        let mut best: Option<((u32, u32), usize)> = None;
        let mut second_best_score: usize = 0;

        for (idx, shared) in shared_counts {
            if shared < 3 {
                continue;
            }
            let ep = &self.synopses[idx];
            let min_len = desc_tokens.len().min(ep.token_count);
            let qualifies =
                shared >= 4 || (shared >= 3 && min_len > 0 && shared * 100 >= min_len * 35);
            if !qualifies {
                continue;
            }

            let substring_bonus = if (norm_desc.len() >= 25
                && ep.norm_overview.contains(&norm_desc))
                || (ep.norm_overview.len() >= 25 && norm_desc.contains(&ep.norm_overview))
            {
                1_000
            } else {
                0
            };
            let score = substring_bonus + shared * 100 + (shared * 100) / min_len.max(1);

            match best {
                Some((_, best_score)) if score > best_score => {
                    second_best_score = best_score;
                    best = Some(((ep.season, ep.episode), score));
                }
                Some((_, _)) => {
                    if score > second_best_score {
                        second_best_score = score;
                    }
                }
                None => {
                    best = Some(((ep.season, ep.episode), score));
                }
            }
        }

        match best {
            Some((ep, best_score)) if best_score > second_best_score => Some(ep),
            _ => None,
        }
    }

    /// Resolves an unnumbered EPG item via subtitle, description title prefix, or synopsis overlap.
    pub fn match_unnumbered(
        &self,
        sub_title: Option<&str>,
        description: Option<&str>,
    ) -> Option<(u32, u32)> {
        sub_title
            .and_then(|sub| self.match_subtitle(sub))
            .or_else(|| description.and_then(|desc| self.match_description_title(desc)))
            .or_else(|| description.and_then(|desc| self.match_description(desc)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn parses_plain_and_gzipped_xmltv_with_sky_channels_and_excludes_plus1() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="SkyOne.uk">
    <display-name>Sky One HD</display-name>
  </channel>
  <channel id="SkyOnePlus1.uk">
    <display-name>Sky One +1</display-name>
  </channel>
  <channel id="SkyShowcase.uk">
    <display-name>Sky Showcase</display-name>
  </channel>
  <programme start="20261203210000 +0000" stop="20261203220000 +0000" channel="SkyOne.uk">
    <title>New: S.W.A.T. Exiles</title>
    <sub-title>Pilot</sub-title>
    <episode-num system="xmltv_ns">0.0.0/1</episode-num>
    <desc>Action drama &amp; thrills.</desc>
  </programme>
  <programme start="20261203220000 +0000" stop="20261203230000 +0000" channel="SkyOnePlus1.uk">
    <title>New: S.W.A.T. Exiles</title>
    <episode-num system="xmltv_ns">0.0.0/1</episode-num>
  </programme>
  <programme start="20260715200000 +0000" stop="20260715210000 +0000" channel="SkyShowcase.uk">
    <title>Summer Drama</title>
    <episode-num system="onscreen">S02E05</episode-num>
  </programme>
</tv>"#;

        let plain = XmltvParser::parse_bytes(xml.as_bytes()).expect("parse plain XMLTV");
        assert_eq!(plain.len(), 2, "Sky One +1 must be excluded");

        let swat = &plain[0];
        assert_eq!(swat.channel_name, "Sky One");
        assert_eq!(swat.provider_id, "sky_tv");
        assert_eq!(swat.title, "New: S.W.A.T. Exiles");
        assert_eq!(swat.normalized_title, "swat exiles");
        assert_eq!(swat.sub_title.as_deref(), Some("Pilot"));
        assert_eq!(swat.season_number, Some(1));
        assert_eq!(swat.episode_number, Some(1));
        assert_eq!(swat.uk_air_date, "2026-12-03");
        assert_eq!(swat.uk_air_time, "21:00");
        assert_eq!(swat.description.as_deref(), Some("Action drama & thrills."));

        // BST check: 20:00 UTC on 2026-07-15 == 21:00 BST
        let summer = &plain[1];
        assert_eq!(summer.channel_name, "Sky Showcase");
        assert_eq!(summer.uk_air_date, "2026-07-15");
        assert_eq!(summer.uk_air_time, "21:00");
        assert_eq!(summer.season_number, Some(2));
        assert_eq!(summer.episode_number, Some(5));

        // Gzipped roundtrip
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(xml.as_bytes()).unwrap();
        let gz = enc.finish().unwrap();
        let from_gz = XmltvParser::parse_bytes(&gz).expect("parse gzipped XMLTV");
        assert_eq!(from_gz, plain);
    }

    #[test]
    fn episode_num_parses_xmltv_ns_and_onscreen_formats() {
        assert_eq!(parse_episode_num("xmltv_ns", "0.2.0/1"), (Some(1), Some(3)));
        assert_eq!(parse_episode_num("xmltv_ns", "19.0."), (Some(20), Some(1)));
        assert_eq!(parse_episode_num("onscreen", "S03E07"), (Some(3), Some(7)));
        assert_eq!(
            parse_episode_num("onscreen", "Series 2, Episode 4"),
            (Some(2), Some(4))
        );
        assert_eq!(parse_episode_num("onscreen", "1x12"), (Some(1), Some(12)));
        assert_eq!(parse_episode_num("onscreen", "Episode 5"), (None, Some(5)));
    }

    #[test]
    fn title_normalization_and_fuzzy_matching_work_safely() {
        assert_eq!(normalize_epg_title("New: S.W.A.T. Exiles"), "swat exiles");
        assert_eq!(normalize_epg_title("All New: Dig (2026)"), "dig");
        assert!(epg_titles_match("S.W.A.T. Exiles", "New: SWAT Exiles"));
        assert!(epg_titles_match("The Gilded Age", "Gilded Age"));
        assert!(epg_titles_match("Dig", "New: Dig"));
        // Short titles and 1-letter-different titles must not fuzzy-match unrelated shows
        assert!(!epg_titles_match("Dig", "Dog"));
        assert!(!epg_titles_match("The Trap", "The Trip"));
        assert!(!epg_titles_match("The Wire", "The Wife"));
        assert!(!epg_titles_match("The Fall", "The Wall"));
        assert!(epg_titles_match("Law & Order", "Law and Order"));
    }

    #[test]
    fn parses_open_epg_sky_one_and_itv1_london_without_episode_num() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="SkyOne.uk"><display-name>Sky One.uk</display-name></channel>
  <channel id="ITV1London.uk"><display-name>ITV1 London.uk</display-name></channel>
  <channel id="ITV1Granada.uk"><display-name>ITV1 Granada.uk</display-name></channel>
  <programme start="20261202230000 +0000" stop="20261203000000 +0000" channel="SkyOne.uk">
    <title>S.W.A.T. Exiles</title>
    <desc>When a foreign dignitary is targeted, the Exiles race to stop a gala attack.</desc>
  </programme>
  <programme start="20261202210000 +0000" stop="20261202220000 +0000" channel="ITV1London.uk">
    <title>Trigger Point</title>
  </programme>
  <programme start="20261202210000 +0000" stop="20261202220000 +0000" channel="ITV1Granada.uk">
    <title>Trigger Point</title>
  </programme>
</tv>"#;

        let progs = XmltvParser::parse_str(xml).expect("parse Open-EPG XML");
        assert_eq!(progs.len(), 2);

        let swat = &progs[0];
        assert_eq!(swat.channel_name, "Sky One");
        assert_eq!(swat.provider_id, "sky_tv");
        assert_eq!(swat.normalized_title, "swat exiles");
        assert_eq!(swat.uk_air_date, "2026-12-02");
        assert_eq!(swat.uk_air_time, "23:00");
        assert_eq!(swat.season_number, None);
        assert_eq!(swat.episode_number, None);

        let itv = &progs[1];
        assert_eq!(itv.channel_name, "ITV1");
        assert_eq!(itv.provider_id, "itvx");
    }

    #[test]
    fn synopsis_matcher_matches_swat_exiles_and_good_daughter_and_rejects_reruns_or_collisions() {
        let swat_episodes = [
            (1, 1, "Hondo Harrelson gets one shot at redemption: build an S.W.A.T. unit from LA's overlooked talent."),
            (1, 5, "When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack."),
            (1, 10, "With bodies piling up and a citywide gala underway, Hondo and the Exiles make their final stand."),
        ];
        assert_eq!(
            match_epg_description_to_episode(
                "When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack.",
                Some("S.W.A.T. Exiles"),
                &swat_episodes,
            ),
            Some((1, 5))
        );

        let good_daughter_episodes = [
            (1, 1, "Lawyer Charlie Quinn finds herself at a school during a shooting, which resurfaces trauma."),
            (1, 5, "Charlie finally tells Sam what really happened in the woods; while at the farmhouse search, Sam uncovers shocking evidence linked to Zack Culpepper."),
            (1, 6, "Huck shows up at the farmhouse, where, after a heated conflict, he makes a staggering revelation about the school shooting."),
        ];
        assert_eq!(
            match_epg_description_to_episode(
                "Charlie reveals the truth about the woods, while Sam uncovers shocking evidence linked to Zack Culpepper. Strong language and distressing scenes.",
                Some("The Good Daughter"),
                &good_daughter_episodes,
            ),
            Some((1, 5))
        );
        assert_eq!(
            match_epg_description_to_episode(
                "Huck makes a staggering revelation. Charlie, Sam and Ben figure out what really happened at the school. Strong language and distressing scenes.",
                Some("The Good Daughter"),
                &good_daughter_episodes,
            ),
            Some((1, 6))
        );

        // Murdoch Mysteries old-season U&Alibi repeat must NOT match S20E1
        let murdoch_s20_only = [(
            20,
            1,
            "Murdoch investigates a mysterious disappearance at a Toronto university robotics exhibition.",
        )];
        let alibi_repeat_desc = "After Ogden is sentenced to three years in prison for the death of an alderman's wife, Murdoch pursues the cocky politician with a vengeance.";
        assert_eq!(
            match_epg_description_to_episode(
                alibi_repeat_desc,
                Some("Murdoch Mysteries"),
                &murdoch_s20_only,
            ),
            None
        );

        // When the actual old season is present, it matches that old episode instead
        let murdoch_with_old = [
            (
                15,
                2,
                "After Ogden is sentenced to three years in prison for the death of an alderman's wife, Murdoch pursues the politician.",
            ),
            (
                20,
                1,
                "Murdoch investigates a mysterious disappearance at a Toronto university robotics exhibition.",
            ),
        ];
        assert_eq!(
            match_epg_description_to_episode(
                alibi_repeat_desc,
                Some("Murdoch Mysteries"),
                &murdoch_with_old,
            ),
            Some((15, 2))
        );

        // Channel 4 Countdown quiz show must NOT match Prime Video drama Countdown
        let countdown_drama = [(
            1,
            1,
            "An LAPD detective is recruited to a secret task force to investigate a Homeland Security officer's assassination.",
        )];
        assert_eq!(
            match_epg_description_to_episode(
                "Colin Murray, Rachel Riley and Susie Dent host, with Jo Good in Dictionary Corner, as contestants race against the clock to pit their wits against vowels, consonants and numbers. [S]",
                Some("Countdown"),
                &countdown_drama,
            ),
            None
        );
    }

    #[test]
    fn strip_epg_title_prefixes_handles_accessibility_and_brand_new_tags() {
        assert_eq!(strip_epg_title_prefixes("Maigret (BSL)"), "Maigret");
        assert_eq!(
            strip_epg_title_prefixes("Brand New: Foo (2026) (AD)"),
            "Foo"
        );
        assert_eq!(
            strip_epg_title_prefixes("**Visually Signed** Yorkshire with Jane McDonald"),
            "Yorkshire with Jane McDonald"
        );
        assert_eq!(
            strip_epg_title_prefixes("Visually Signed: Some Show (S)"),
            "Some Show"
        );
        assert_eq!(
            strip_epg_title_prefixes("The Office (US)"),
            "The Office (US)"
        );
        assert_eq!(normalize_epg_title("Maigret (BSL)"), "maigret");
        assert_eq!(normalize_epg_title("The Office (US)"), "the office us");
    }

    #[test]
    fn match_epg_description_title_to_episode_matches_open_epg_prefixes() {
        let maigret_episodes = [
            (1, 5, "Maigret Comes Home (1)"),
            (1, 6, "Maigret Comes Home (2)"),
            (2, 1, "\"The Hanged Man\" (1)"),
            (2, 2, "\"The Hanged Man\" (2)"),
            (2, 3, "Episode 3"),
        ];

        assert_eq!(
            match_epg_description_title_to_episode(
                "Maigret Comes Home: Part 1: When a student is stabbed to death, Maigret digs into the killer's psychology.",
                &maigret_episodes,
            ),
            Some((1, 5))
        );
        assert_eq!(
            match_epg_description_title_to_episode(
                "Maigret Comes Home - Part One: When a student is stabbed to death.",
                &maigret_episodes,
            ),
            Some((1, 5))
        );
        assert_eq!(
            match_epg_description_title_to_episode(
                "The Hanged Man: Part 1: Maigret investigates a young woman's death.",
                &maigret_episodes,
            ),
            Some((2, 1))
        );
        assert_eq!(
            match_epg_description_title_to_episode(
                "Episode 3: Something happens in this episode.",
                &maigret_episodes,
            ),
            None
        );
        assert_eq!(
            match_epg_description_title_to_episode(
                "Pilot: Something happens in this episode.",
                &maigret_episodes,
            ),
            None
        );
    }

    #[test]
    fn show_episode_matcher_matches_existing_functions_and_handles_ties() {
        let episodes = [
            (
                1,
                1,
                "Clean Entry",
                Some("Hondo Harrelson gets one shot at redemption: build an S.W.A.T. unit from LA's overlooked talent."),
            ),
            (
                1,
                5,
                "Molotov Cocktail Attire",
                Some("When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack."),
            ),
            (
                1,
                6,
                "Duplicate Name",
                Some("Unique synopsis about an underground bunker and a missing cipher key."),
            ),
            (
                2,
                1,
                "Duplicate Name",
                Some("Different episode with a mountain rescue and an avalanche."),
            ),
            (
                2,
                2,
                "Maigret Comes Home (1)",
                Some("A student is stabbed to death in Paris."),
            ),
            (
                2,
                3,
                "Tie Alpha",
                Some("Detects stolen paintings from a London gallery during a thunderstorm."),
            ),
            (
                2,
                4,
                "Tie Beta",
                Some("Detects stolen paintings from a London gallery during a thunderstorm."),
            ),
        ];

        let matcher = ShowEpisodeMatcher::new(
            Some("S.W.A.T. Exiles"),
            episodes.iter().map(|&(s, e, n, ov)| (s, e, n, ov)),
        );

        // Unique subtitle
        assert_eq!(matcher.match_subtitle("Clean Entry"), Some((1, 1)));
        // Ambiguous subtitle
        assert_eq!(matcher.match_subtitle("Duplicate Name"), None);
        // Ignored generic subtitles
        assert_eq!(matcher.match_subtitle("TBA"), None);
        assert_eq!(matcher.match_subtitle("Pilot"), None);
        assert_eq!(matcher.match_subtitle("Episode 3"), None);

        // Description title prefix
        assert_eq!(
            matcher.match_description_title("Maigret Comes Home: Part 1: Student stabbed."),
            Some((2, 2))
        );
        assert_eq!(
            matcher.match_description_title("Duplicate Name: Something else."),
            None
        );

        // Synopsis overlap
        assert_eq!(
            matcher.match_description(
                "When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack."
            ),
            Some((1, 5))
        );

        // Tie rejection
        assert_eq!(
            matcher.match_description(
                "Detects stolen paintings from a London gallery during a thunderstorm."
            ),
            None
        );

        // Insufficient overlap
        assert_eq!(
            matcher.match_description("Totally unrelated quiz show description."),
            None
        );

        // Combined match_unnumbered precedence
        assert_eq!(
            matcher.match_unnumbered(Some("Clean Entry"), Some("Unrelated desc")),
            Some((1, 1))
        );
        assert_eq!(
            matcher.match_unnumbered(
                Some("TBA"),
                Some("Maigret Comes Home: Part 1: Student stabbed.")
            ),
            Some((2, 2))
        );
        assert_eq!(
            matcher.match_unnumbered(
                None,
                Some("Unique synopsis about an underground bunker and a missing cipher key.")
            ),
            Some((1, 6))
        );
    }
}
