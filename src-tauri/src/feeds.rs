//! Turning whatever the user pastes into a subscription, and reading feeds.
//! Every source ends up as RSS/Atom except 小宇宙, whose show page carries its latest episodes.
use crate::model::*;
use crate::net;
use anyhow::{anyhow, Result};
use regex::Regex;
use roxmltree::{Document, Node, ParsingOptions};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

pub const MAX_EPISODES: usize = 300;

pub enum Source {
    Feed(String),
    Xiaoyuzhou(String),
    YouTubeVideo(String),
    XiaoyuzhouEpisode(String),
}

fn re(p: &str) -> Regex { Regex::new(p).unwrap() }

/// A channel's long-form uploads (the "UULF" playlist), so Shorts do not crowd out real episodes.
pub fn channel_feed(channel_id: &str) -> String {
    format!("https://www.youtube.com/feeds/videos.xml?playlist_id=UULF{}", &channel_id[2..])
}

fn youtube_host(url: &reqwest::Url) -> bool {
    url.host_str().is_some_and(|host| host == "youtube.com" || host.ends_with(".youtube.com"))
}

pub fn is_youtube_channel_id(id: &str) -> bool {
    id.len() == 24 && id.starts_with("UC")
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn youtube_channel_id_from_feed(feed: &str) -> Option<String> {
    let url = reqwest::Url::parse(feed).ok()?;
    if !youtube_host(&url) || url.path() != "/feeds/videos.xml" { return None; }
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "channel_id" if is_youtube_channel_id(&value) => return Some(value.into_owned()),
            "playlist_id" => {
                if let Some(suffix) = value.strip_prefix("UULF").or_else(|| value.strip_prefix("UU")) {
                    let id = format!("UC{suffix}");
                    if is_youtube_channel_id(&id) { return Some(id); }
                }
            }
            _ => {}
        }
    }
    None
}

pub fn is_youtube_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn youtube_video_id(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    let mut path = url.path_segments()?;
    let first = path.next()?;
    let id = if url.host_str() == Some("youtu.be") {
        first.to_string()
    } else if youtube_host(&url) {
        match first {
            "watch" => url.query_pairs().find(|(key, _)| key == "v")?.1.into_owned(),
            "shorts" | "live" | "embed" => path.next()?.to_string(),
            _ => return None,
        }
    } else {
        return None;
    };
    is_youtube_video_id(&id).then_some(id)
}

/// Works out what a pasted link points at. May fetch a page (YouTube handles, Apple Podcasts ids, HTML pages).
fn normalize_feed_scheme(input: &str) -> String {
    let trimmed = input.trim();
    for prefix in ["feed:", "feeds:", "itpc:", "pcast:", "podcast:", "podcasts:"] {
        if trimmed.len() > prefix.len() && trimmed[..prefix.len()].eq_ignore_ascii_case(prefix) {
            let rest = &trimmed[prefix.len()..];
            if rest.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://")) {
                return format!("http://{}", &rest[7..]);
            }
            if rest.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
                return format!("https://{}", &rest[8..]);
            }
            if let Some(host) = rest.strip_prefix("//") {
                return format!("https://{host}");
            }
        }
    }
    if trimmed.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://")) {
        return format!("http://{}", &trimmed[7..]);
    }
    if trimmed.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
        return format!("https://{}", &trimmed[8..]);
    }
    trimmed.to_string()
}

pub async fn resolve(input: &str) -> Result<Source> {
    let normalized = normalize_feed_scheme(input);
    let input = normalized.as_str();
    if input.is_empty() {
        return Err(anyhow!("请粘贴链接"));
    }
    let url = if input.starts_with("http://") || input.starts_with("https://") { input.to_string() } else if input.starts_with('@') {
        format!("https://www.youtube.com/{input}")
    } else {
        format!("https://{input}")
    };
    if let Some(id) = youtube_video_id(&url) { return Ok(Source::YouTubeVideo(id)); }
    let parsed = reqwest::Url::parse(&url)?;
    if youtube_host(&parsed) {
        if matches!(parsed.path(), "/playlist" | "/watch") {
            if let Some((_, list)) = parsed.query_pairs().find(|(key, value)| key == "list"
                && !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
            {
                return Ok(Source::Feed(format!("https://www.youtube.com/feeds/videos.xml?playlist_id={list}")));
            }
        }
        if let Some(id) = parsed.path().strip_prefix("/channel/").and_then(|path| path.split('/').next()).filter(|id| is_youtube_channel_id(id)) {
            return Ok(Source::Feed(channel_feed(id)));
        }
        if parsed.path() == "/feeds/videos.xml" {
            return Ok(Source::Feed(url));
        }
        let html = net::get_text(&url).await?;
        let id = re(r#"<link rel="canonical" href="https://www\.youtube\.com/channel/(UC[A-Za-z0-9_-]{22})""#)
            .captures(&html)
            .or_else(|| re(r#""externalId":"(UC[A-Za-z0-9_-]{22})""#).captures(&html))
            .or_else(|| re(r#""channelId":"(UC[A-Za-z0-9_-]{22})""#).captures(&html))
            .map(|c| c[1].to_string())
            .ok_or_else(|| anyhow!("没有在这个页面找到 YouTube 频道"))?;
        return Ok(Source::Feed(channel_feed(&id)));
    }
    if url.contains("podcasts.apple.com") {
        let id = re(r"/id(\d+)").captures(&url).map(|c| c[1].to_string()).ok_or_else(|| anyhow!("无法识别 Apple Podcasts 链接"))?;
        let v: serde_json::Value = net::client()
            .get(format!("https://itunes.apple.com/lookup?id={id}&entity=podcast"))
            .send()
            .await?
            .json()
            .await?;
        let feed = v["results"][0]["feedUrl"].as_str().ok_or_else(|| anyhow!("这档节目没有公开 RSS（可能是 Apple 独家）"))?;
        return Ok(Source::Feed(feed.to_string()));
    }
    if url.contains("xiaoyuzhoufm.com/podcast/") {
        return Ok(Source::Xiaoyuzhou(url));
    }
    if url.contains("xiaoyuzhoufm.com/episode/") {
        return Ok(Source::XiaoyuzhouEpisode(url));
    }
    // Anything else: a feed, or a page that links one.
    let body = net::get_text(&url).await?;
    let head = body.trim_start().get(..800).unwrap_or(body.trim_start());
    if head.starts_with("<?xml") || head.contains("<rss") || head.contains("<feed") {
        return Ok(Source::Feed(url));
    }
    if let Some(c) = re(r#"<link[^>]+type="application/(?:rss|atom)\+xml"[^>]*href="([^"]+)""#).captures(&body) {
        let href = crate::transcript::decode_entities(&c[1]);
        let abs = reqwest::Url::parse(&url)?.join(&href)?;
        return Ok(Source::Feed(abs.to_string()));
    }
    Err(anyhow!("没有识别出订阅源。支持 YouTube 频道/视频、Apple Podcasts、小宇宙和 RSS 链接"))
}

// ---- RSS / Atom ---------------------------------------------------------------------------------

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}
fn child_ns<'a, 'i>(n: Node<'a, 'i>, ns: &str, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name && c.tag_name().namespace().is_some_and(|x| x.contains(ns)))
}
fn text_of(n: Option<Node>) -> Option<String> {
    let t: String = n?.descendants().filter(|d| d.is_text()).map(|d| d.text().unwrap_or("")).collect();
    let t = t.trim().to_string();
    (!t.is_empty()).then_some(t)
}
fn plain_child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name && c.tag_name().namespace().is_none_or(|x| x.is_empty() || x.contains("Atom")))
}

fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    // Feeds often get the weekday wrong, which strict RFC 2822 parsing rejects; it is redundant anyway.
    let no_weekday = s.split_once(", ").filter(|(d, _)| d.len() <= 9 && d.chars().all(|c| c.is_ascii_alphabetic())).map(|(_, r)| r).unwrap_or(s);
    chrono::DateTime::parse_from_rfc2822(no_weekday)
        .or_else(|_| chrono::DateTime::parse_from_rfc2822(s))
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(s))
        .or_else(|_| chrono::DateTime::parse_from_str(s, "%a, %d %b %Y %H:%M:%S %Z"))
        .map(|d| d.timestamp_millis())
        .ok()
}

fn parse_duration(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(v) = s.parse::<f64>() {
        return (v > 0.0).then_some(v);
    }
    let mut total = 0.0;
    for p in s.split(':') {
        total = total * 60.0 + p.trim().parse::<f64>().ok()?;
    }
    (total > 0.0).then_some(total)
}

/// Preferred transcript type when a feed lists several.
fn transcript_rank(kind: &str) -> i32 {
    match kind {
        k if k.contains("vtt") => 4,
        k if k.contains("srt") || k.contains("subrip") => 3,
        k if k.contains("json") => 2,
        _ => 0,
    }
}

pub fn parse_feed(xml: &str, feed_url: &str) -> Result<(Show, Vec<Episode>)> {
    parse_feed_limit(xml, feed_url, MAX_EPISODES)
}

pub fn parse_feed_limit(xml: &str, feed_url: &str, limit: usize) -> Result<(Show, Vec<Episode>)> {
    let opts = ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(xml, opts).map_err(|e| anyhow!("订阅源格式错误：{e}"))?;
    let root = doc.root_element();
    let show_id = short_hash(feed_url, 16);
    let mut episodes = Vec::new();
    if root.tag_name().name() == "feed" {
        // Atom (YouTube channels and playlists).
        let youtube = feed_url.contains("youtube.com");
        let title = text_of(child(root, "title")).unwrap_or_default();
        let author = child(root, "author").and_then(|a| text_of(child(a, "name")));
        // A channel's uploads playlist is titled "Videos"; the channel is what the user subscribed to.
        let title = if youtube && feed_url.contains("playlist_id=UU") { author.clone().unwrap_or(title) } else { title };
        let link = root.children().find(|c| c.tag_name().name() == "link" && c.attribute("rel") == Some("alternate")).and_then(|l| l.attribute("href")).map(String::from);
        for e in root.children().filter(|c| c.tag_name().name() == "entry").take(limit) {
            let video_id = text_of(child_ns(e, "youtube", "videoId"));
            let guid = video_id.clone().or_else(|| text_of(child(e, "id"))).unwrap_or_default();
            let group = child_ns(e, "search.yahoo.com/mrss", "group");
            let cover = group.and_then(|g| child_ns(g, "mrss", "thumbnail")).and_then(|t| t.attribute("url")).map(String::from);
            let notes = group.and_then(|g| text_of(child_ns(g, "mrss", "description"))).or_else(|| text_of(child(e, "summary")));
            let link = e.children().find(|c| c.tag_name().name() == "link").and_then(|l| l.attribute("href")).map(String::from);
            // Shorts are not what anyone subscribes to a channel for.
            if link.as_deref().is_some_and(|l| l.contains("/shorts/")) { continue; }
            episodes.push(Episode {
                id: short_hash(&format!("{show_id}:{guid}"), 20),
                show_id: show_id.clone(),
                guid,
                title: text_of(child(e, "title")).unwrap_or_default(),
                published: text_of(child(e, "published")).and_then(|d| parse_date(&d)),
                video_id,
                link,
                cover,
                notes: notes.map(|n| n.chars().take(20_000).collect()),
                ..Default::default()
            });
        }
        let cover = episodes.first().and_then(|e| e.cover.clone());
        let show = Show { id: show_id, kind: if youtube { "youtube" } else { "podcast" }.into(), title, author, cover, feed_url: feed_url.into(), link, description: None, updated_at: now_ms(), unplayed: 0 };
        return Ok((show, episodes));
    }
    let channel = child(root, "channel").ok_or_else(|| anyhow!("不是 RSS 订阅源"))?;
    let cover = child_ns(channel, "itunes", "image")
        .and_then(|i| i.attribute("href"))
        .map(String::from)
        .or_else(|| plain_child(channel, "image").and_then(|i| text_of(child(i, "url"))));
    for item in channel.children().filter(|c| c.tag_name().name() == "item").take(limit) {
        let enclosure = child(item, "enclosure");
        let audio = enclosure.and_then(|e| e.attribute("url")).map(|u| u.trim().to_string());
        let link = text_of(plain_child(item, "link"));
        let video_id = link.as_deref().and_then(youtube_video_id);
        if audio.is_none() && video_id.is_none() { continue; }
        let guid = text_of(child(item, "guid")).or_else(|| audio.clone()).unwrap_or_default();
        let transcript = item
            .children()
            .filter(|c| c.tag_name().name() == "transcript" && c.tag_name().namespace().is_some_and(|n| n.contains("podcastindex")))
            .filter_map(|t| Some((t.attribute("url")?.to_string(), t.attribute("type").unwrap_or("").to_lowercase())))
            .filter(|(_, k)| transcript_rank(k) > 0)
            .max_by_key(|(_, k)| transcript_rank(k));
        let notes = text_of(child_ns(item, "purl.org/rss/1.0/modules/content", "encoded"))
            .or_else(|| text_of(plain_child(item, "description")))
            .or_else(|| text_of(child_ns(item, "itunes", "summary")));
        episodes.push(Episode {
            id: short_hash(&format!("{show_id}:{guid}"), 20),
            show_id: show_id.clone(),
            guid,
            title: text_of(plain_child(item, "title")).unwrap_or_default(),
            published: text_of(child(item, "pubDate")).and_then(|d| parse_date(&d)),
            duration: text_of(child_ns(item, "itunes", "duration")).and_then(|d| parse_duration(&d)),
            audio_url: audio,
            video_id,
            link,
            cover: child_ns(item, "itunes", "image").and_then(|i| i.attribute("href")).map(String::from),
            notes: notes.map(|n| n.chars().take(40_000).collect()),
            transcript_url: transcript.as_ref().map(|t| t.0.clone()),
            transcript_type: transcript.map(|t| t.1),
            ..Default::default()
        });
    }
    let show = Show {
        id: show_id,
        kind: "podcast".into(),
        title: text_of(plain_child(channel, "title")).unwrap_or_default(),
        author: text_of(child_ns(channel, "itunes", "author")),
        cover,
        feed_url: feed_url.into(),
        link: text_of(plain_child(channel, "link")),
        description: text_of(plain_child(channel, "description")).map(|d| d.chars().take(2000).collect()),
        updated_at: now_ms(),
        unplayed: 0,
    };
    Ok((show, episodes))
}

// ---- 小宇宙 ---------------------------------------------------------------------------------------

fn next_data(html: &str) -> Result<serde_json::Value> {
    let c = re(r#"(?s)<script id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).captures(html).ok_or_else(|| anyhow!("小宇宙页面结构变化，读取失败"))?;
    Ok(serde_json::from_str(&c[1])?)
}

fn xyz_episode(e: &serde_json::Value, show_id: &str) -> Option<Episode> {
    let eid = e["eid"].as_str()?;
    Some(Episode {
        id: short_hash(&format!("{show_id}:{eid}"), 20),
        show_id: show_id.to_string(),
        guid: eid.to_string(),
        title: e["title"].as_str().unwrap_or_default().to_string(),
        published: e["pubDate"].as_str().and_then(parse_date),
        duration: e["duration"].as_f64(),
        audio_url: e["enclosure"]["url"].as_str().or_else(|| e["media"]["source"]["url"].as_str()).map(String::from),
        link: Some(format!("https://www.xiaoyuzhoufm.com/episode/{eid}")),
        cover: e["image"]["picUrl"].as_str().map(String::from),
        notes: e["shownotes"].as_str().or_else(|| e["description"].as_str()).map(String::from),
        ..Default::default()
    })
}

pub async fn xiaoyuzhou_show(url: &str) -> Result<(Show, Vec<Episode>)> {
    let v = next_data(&net::get_text(url).await?)?;
    let p = &v["props"]["pageProps"]["podcast"];
    let pid = p["pid"].as_str().ok_or_else(|| anyhow!("没有找到小宇宙节目"))?;
    let feed_url = format!("https://www.xiaoyuzhoufm.com/podcast/{pid}");
    let show_id = short_hash(&feed_url, 16);
    let episodes = p["episodes"].as_array().into_iter().flatten().filter_map(|e| xyz_episode(e, &show_id)).collect();
    let show = Show {
        id: show_id,
        kind: "xiaoyuzhou".into(),
        title: p["title"].as_str().unwrap_or_default().into(),
        author: p["author"].as_str().map(String::from),
        cover: p["image"]["middlePicUrl"].as_str().or_else(|| p["image"]["picUrl"].as_str()).map(String::from),
        feed_url: feed_url.clone(),
        link: Some(feed_url),
        description: p["description"].as_str().map(String::from),
        updated_at: now_ms(),
        unplayed: 0,
    };
    Ok((show, episodes))
}

pub async fn xiaoyuzhou_episode(url: &str) -> Result<Episode> {
    let v = next_data(&net::get_text(url).await?)?;
    let e = &v["props"]["pageProps"]["episode"];
    let mut ep = xyz_episode(e, "single").ok_or_else(|| anyhow!("没有找到这集节目"))?;
    ep.cover = ep.cover.or_else(|| e["podcast"]["image"]["middlePicUrl"].as_str().map(String::from));
    Ok(ep)
}

pub async fn fetch_show(feed_url: &str, kind: &str) -> Result<(Show, Vec<Episode>)> {
    if kind == "xiaoyuzhou" {
        return xiaoyuzhou_show(feed_url).await;
    }
    let preferred = match net::get_text(feed_url).await {
        Ok(xml) => parse_feed(&xml, feed_url),
        Err(error) => Err(error),
    };
    if !preferred.as_ref().is_ok_and(|(_, episodes)| !episodes.is_empty())
        && feed_url.contains("playlist_id=UULF")
    {
        if let Some(id) = youtube_channel_id_from_feed(feed_url) {
            let all = format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}");
            return parse_feed(&net::get_text(&all).await?, feed_url);
        }
    }
    preferred
}

// ---- search -------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub feed_url: String,
    pub genre: Option<String>,
    pub episodes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'static str>,
}

pub async fn search_podcasts(term: &str, country: &str) -> Result<Vec<SearchResult>> {
    let (channels, podcasts) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(8), search_youtube_channels(term)),
        search_apple(term, country)
    );
    let channels = channels.map_err(anyhow::Error::from).and_then(|result| result);
    match (channels, podcasts) {
        (Ok(mut channels), Ok(podcasts)) => { channels.extend(podcasts); Ok(channels) }
        (Ok(channels), Err(_)) if !channels.is_empty() => Ok(channels),
        (_, Ok(podcasts)) => Ok(podcasts),
        (_, Err(error)) => Err(error),
    }
}

async fn search_youtube_channels(term: &str) -> Result<Vec<SearchResult>> {
    let url = format!("https://www.youtube.com/results?search_query={}&sp=EgIQAg%253D%253D", urlencoding::encode(term));
    let results = youtube_search_results(&net::get_text(&url).await?)?;
    if !results.is_empty() { return Ok(results); }
    youtube_search_results(&net::get_text(&url).await?)
}

fn youtube_search_results(html: &str) -> Result<Vec<SearchResult>> {
    let data = re(r"(?s)\bvar\s+ytInitialData\s*=\s*(\{.*?\});\s*</script>")
        .captures(html).ok_or_else(|| anyhow!("没有在这个页面找到 YouTube 频道"))?;
    let data: Value = serde_json::from_str(&data[1])?;
    let mut results = Vec::new();
    collect_channels(&data, &mut results);
    Ok(results)
}

fn collect_channels(value: &Value, results: &mut Vec<SearchResult>) {
    if results.len() >= 3 { return; }
    if let Some(channel) = value.get("channelRenderer") {
        let Some(id) = channel["channelId"].as_str().filter(|id| is_youtube_channel_id(id)) else { return };
        let Some(title) = channel["title"]["simpleText"].as_str().or_else(|| channel["title"]["runs"][0]["text"].as_str()).filter(|title| !title.is_empty()) else { return };
        let feed_url = channel_feed(id);
        if results.iter().any(|result| result.feed_url == feed_url) { return; }
        let cover = channel["thumbnail"]["thumbnails"].as_array().and_then(|images| images.last())
            .and_then(|image| image["url"].as_str())
            .map(|url| if url.starts_with("//") { format!("https:{url}") } else { url.to_string() })
            .filter(|url| reqwest::Url::parse(url).is_ok_and(|url| url.scheme() == "https" && matches!(url.host_str(), Some("yt3.ggpht.com" | "yt3.googleusercontent.com"))));
        results.push(SearchResult {
            title: title.into(), author: channel["subscriberCountText"]["simpleText"].as_str()
                .filter(|handle| handle.starts_with('@')).unwrap_or("").into(),
            cover, feed_url, genre: None, episodes: None, source: Some("youtube"),
        });
        return;
    }
    match value {
        Value::Object(children) => for child in children.values() { collect_channels(child, results); },
        Value::Array(children) => for child in children { collect_channels(child, results); },
        _ => {}
    }
}

async fn search_apple(term: &str, country: &str) -> Result<Vec<SearchResult>> {
    let url = format!(
        "https://itunes.apple.com/search?media=podcast&entity=podcast&limit=25&country={}&term={}",
        country,
        urlencoding::encode(term)
    );
    let v: serde_json::Value = net::get_json(&url).await?;
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(SearchResult {
                title: r["collectionName"].as_str()?.into(),
                author: r["artistName"].as_str().unwrap_or("").into(),
                cover: r["artworkUrl600"].as_str().or_else(|| r["artworkUrl100"].as_str()).map(String::from),
                feed_url: r["feedUrl"].as_str()?.into(),
                genre: r["primaryGenreName"].as_str().map(String::from),
                episodes: r["trackCount"].as_i64(),
                source: None,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rss_with_transcript() {
        let xml = r#"<?xml version="1.0"?><rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" xmlns:podcast="https://podcastindex.org/namespace/1.0"><channel><title>Show</title><itunes:image href="https://x/c.jpg"/>
        <item><title>Ep 1</title><guid>g1</guid><pubDate>Mon, 10 Nov 2026 10:00:00 GMT</pubDate><itunes:duration>1:02:03</itunes:duration>
        <enclosure url="https://x/1.mp3" type="audio/mpeg"/><podcast:transcript url="https://x/1.json" type="application/json"/><podcast:transcript url="https://x/1.vtt" type="text/vtt"/></item></channel></rss>"#;
        let (s, e) = parse_feed(xml, "https://x/feed").unwrap();
        assert_eq!(s.title, "Show");
        assert_eq!(s.cover.as_deref(), Some("https://x/c.jpg"));
        assert_eq!(e[0].duration, Some(3723.0));
        assert_eq!(e[0].transcript_url.as_deref(), Some("https://x/1.vtt"));
        assert!(e[0].published.is_some());
    }
    #[test]
    fn video_ids() {
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("https://youtu.be/dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
    }

    #[test]
    fn feed_scheme_normalization() {
        assert_eq!(normalize_feed_scheme("feed://example.com/rss.xml"), "https://example.com/rss.xml");
        assert_eq!(normalize_feed_scheme("ITPC://podcasts.example.com/feed"), "https://podcasts.example.com/feed");
        assert_eq!(normalize_feed_scheme("pcast://example.com/rss"), "https://example.com/rss");
        assert_eq!(normalize_feed_scheme("podcast://example.com/rss"), "https://example.com/rss");
        assert_eq!(normalize_feed_scheme("feed:https://example.com/rss.xml"), "https://example.com/rss.xml");
        assert_eq!(normalize_feed_scheme("HTTPS://Example.com/Feed"), "https://Example.com/Feed");
    }

    #[tokio::test]
    async fn youtube_links_keep_video_and_channel_identity() {
        let video = "M7lc1UVf-VE";
        for url in [
            "https://m.youtube.com/watch?si=TY6qWRhJ5nkNq8pv&v=M7lc1UVf-VE",
            "https://youtu.be/M7lc1UVf-VE",
            "https://www.youtube.com/embed/M7lc1UVf-VE",
        ] {
            let Source::YouTubeVideo(id) = resolve(url).await.unwrap() else { panic!("video URL"); };
            assert_eq!(id, video);
        }
        assert!(youtube_video_id("https://m.youtube.com/watch?v=M7lc1UVf-VE-longer").is_none());
        let channel_id = "UCLA_DiR1FfKNvjuUpBHmylQ";
        let feed = channel_feed(channel_id);
        let Source::Feed(channel) = resolve("https://www.youtube.com/channel/UCLA_DiR1FfKNvjuUpBHmylQ/videos").await.unwrap()
            else { panic!("channel URL"); };
        let Source::Feed(playlist) = resolve("https://www.youtube.com/playlist?list=UULFLA_DiR1FfKNvjuUpBHmylQ").await.unwrap()
            else { panic!("playlist URL"); };
        assert_eq!(channel, feed);
        assert_eq!(playlist, feed);
        assert_eq!(youtube_channel_id_from_feed(&feed).as_deref(), Some(channel_id));
        assert_eq!(youtube_channel_id_from_feed("https://www.youtube.com/feeds/videos.xml?channel_id=UCLA_DiR1FfKNvjuUpBHmylQ").as_deref(), Some(channel_id));
    }

    /// Network: the 小宇宙 page carries the full shownotes that rss.qiaomu.ai cuts to ~300 characters.
    #[tokio::test]
    #[ignore]
    async fn xiaoyuzhou_full_shownotes() {
        let ep = xiaoyuzhou_episode("https://www.xiaoyuzhoufm.com/episode/6af9e512fe62f8f52c4ba6fb").await.unwrap();
        let n = ep.notes.unwrap_or_default();
        println!("shownotes chars: {}", n.chars().count());
        assert!(n.chars().count() > 600);
    }

    #[tokio::test]
    #[ignore = "Requires public YouTube and Apple network access"]
    async fn live_youtube_search_feed_and_video_author() {
        let channels = search_podcasts("NASA", "US").await.unwrap();
        let nasa_id = "UCLA_DiR1FfKNvjuUpBHmylQ";
        let nasa = channels.iter().find(|result| youtube_channel_id_from_feed(&result.feed_url).as_deref() == Some(nasa_id))
            .expect("NASA in the YouTube channel search");
        assert_eq!(nasa.source, Some("youtube"));
        let (show, episodes) = fetch_show(&nasa.feed_url, "youtube").await.unwrap();
        assert_eq!(show.title, "NASA");
        assert!(!episodes.is_empty() && episodes.iter().all(|episode| episode.video_id.is_some() && episode.show_id == show.id));
        let vendor_video = "M7lc1UVf-VE";
        let author = crate::youtube::video_author(vendor_video).await.unwrap();
        assert_eq!(author.author_name, "Google for Developers");
        let Source::Feed(feed) = resolve(&author.author_url).await.unwrap() else { panic!("YouTube channel feed"); };
        assert!(youtube_channel_id_from_feed(&feed).is_some());
        let podcasts = search_podcasts("Radiolab", "US").await.unwrap();
        assert!(podcasts.iter().any(|result| result.source.is_none() && result.title == "Radiolab"));
    }
}
