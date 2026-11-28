use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, clap::ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    Spotify,
    YoutubeMusic,
    AppleMusic,
    Deezer,
    Tidal,
    Youtube,
    Anghami,
}

pub trait MusicProvider {
    fn name(&self) -> &'static str;
    fn build_search_url(&self, song: &str, artist: &str, storefront: &str) -> Result<Url>;
}
impl MusicProvider for Provider {
    fn name(&self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::YoutubeMusic => "youtube_music",
            Self::AppleMusic => "apple_music",
            Self::Deezer => "deezer",
            Self::Tidal => "tidal",
            Self::Youtube => "youtube",
            Self::Anghami => "anghami",
        }
    }
    fn build_search_url(&self, song: &str, artist: &str, storefront: &str) -> Result<Url> {
        let query = format!("{song} {artist}");
        let mut url = match self {
            Self::Spotify => Url::parse("https://open.spotify.com/search/")?,
            Self::YoutubeMusic => Url::parse("https://music.youtube.com/search")?,
            Self::AppleMusic => {
                if storefront.len() != 2 || !storefront.bytes().all(|x| x.is_ascii_lowercase()) {
                    bail!("Invalid Apple Music storefront");
                }
                Url::parse(&format!("https://music.apple.com/{storefront}/search"))?
            }
            Self::Deezer => Url::parse("https://www.deezer.com/search/")?,
            Self::Tidal => Url::parse("https://listen.tidal.com/search")?,
            Self::Youtube => Url::parse("https://www.youtube.com/results")?,
            Self::Anghami => Url::parse("https://play.anghami.com/search/")?,
        };
        match self {
            Self::Spotify | Self::Deezer | Self::Anghami => {
                url.path_segments_mut()
                    .map_err(|_| anyhow::anyhow!("Invalid provider URL"))?
                    .pop_if_empty()
                    .push(&query);
            }
            Self::YoutubeMusic | Self::Tidal => {
                url.query_pairs_mut().append_pair("q", &query);
            }
            Self::AppleMusic => {
                url.query_pairs_mut().append_pair("term", &query);
            }
            Self::Youtube => {
                url.query_pairs_mut().append_pair("search_query", &query);
            }
        }
        Ok(url)
    }
}
