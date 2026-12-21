//! The downloads a page follows: how much of each the server has sent, so that the page can
//! show how far a download is. A browser saves a download itself and tells the page nothing
//! about it. So the page gives each download a token of its own making
//! (`/files/<path>?download=<token>`), the answer in bytes counts what it sends under that
//! token, and the page asks `/api/downloads?tokens=<token>,<token>` how far they are.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::locking::lock;
use crate::protocol::FailureKind;
use crate::protocol::{Download, DownloadState, Line};
use crate::server::http::{answer_with_error, answer_with_line_and_headers, IncomingRequest};

/// How many downloads are remembered. When there are more, the oldest is forgotten: a page
/// asks about a download while it runs and shortly after, not hours later.
pub const REMEMBERED: usize = 256;

/// The fewest and the most characters a token has.
const TOKEN_LENGTHS: std::ops::RangeInclusive<usize> = 16..=64;

/// Every download that is followed, the oldest first.
pub struct Downloads {
    followed: Mutex<VecDeque<Arc<Followed>>>,
}

/// One download that is followed: its token, and how far it is.
pub struct Followed {
    token: String,
    progress: Mutex<Progress>,
}

/// How far a download is.
struct Progress {
    sent: u64,
    total: u64,
    state: DownloadState,
}

/// Whether `text` can be the token of a download: 16 to 64 letters of a to z and digits. A
/// page makes its tokens of random hex digits.
pub fn is_token(text: &str) -> bool {
    TOKEN_LENGTHS.contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

impl Downloads {
    /// No downloads yet.
    pub fn new() -> Downloads {
        Downloads {
            followed: Mutex::new(VecDeque::new()),
        }
    }

    /// Starts to follow a download under `token`, with nothing sent yet. A download that was
    /// followed under the same token is forgotten: a browser that takes a download up again
    /// asks for the file anew, and the page is told about the newer request.
    pub fn follow(&self, token: &str) -> Arc<Followed> {
        let download = Arc::new(Followed {
            token: token.to_string(),
            progress: Mutex::new(Progress {
                sent: 0,
                total: 0,
                state: DownloadState::Sending,
            }),
        });
        let mut followed = lock(&self.followed);
        followed.retain(|earlier| earlier.token != token);
        followed.push_back(Arc::clone(&download));
        while followed.len() > REMEMBERED {
            followed.pop_front();
        }
        download
    }

    /// How far the downloads with these tokens are, in the order of the tokens. A token that
    /// no download has is left out: the browser has not asked for that file yet.
    pub fn states_of(&self, tokens: &[&str]) -> Vec<Download> {
        let followed = lock(&self.followed);
        tokens
            .iter()
            .filter_map(|token| followed.iter().find(|download| download.token == *token))
            .map(|download| download.as_it_is())
            .collect()
    }
}

impl Default for Downloads {
    /// No downloads yet.
    fn default() -> Downloads {
        Downloads::new()
    }
}

impl Followed {
    /// The file was looked at: it has `total` bytes, and the answer begins at byte `first` of
    /// it, which is 0 unless the browser asked for a later part.
    pub fn begins(&self, first: u64, total: u64) {
        let mut progress = lock(&self.progress);
        progress.sent = first;
        progress.total = total;
    }

    /// `count` more bytes were sent.
    pub fn sent(&self, count: u64) {
        let mut progress = lock(&self.progress);
        progress.sent = progress.sent.saturating_add(count);
    }

    /// Every byte was sent.
    pub fn is_whole(&self) {
        lock(&self.progress).state = DownloadState::Whole;
    }

    /// It ended before its last byte, or never began, because of `error`.
    pub fn broke(&self, error: &str) {
        lock(&self.progress).state = DownloadState::Broken {
            error: error.to_string(),
        };
    }

    /// How far it is right now, as the page is told.
    fn as_it_is(&self) -> Download {
        let progress = lock(&self.progress);
        Download {
            token: self.token.clone(),
            sent: progress.sent,
            total: progress.total,
            state: progress.state.clone(),
        }
    }
}

/// `GET /api/downloads?tokens=T,T,…`: one `Downloads` line with how far the downloads with
/// these tokens are. The tokens are separated by commas; text that cannot be a token is a 400.
pub fn answer_downloads(downloads: &Downloads, request: IncomingRequest) {
    let Some(text) = request.query_value("tokens") else {
        return answer_with_error(
            request,
            400,
            FailureKind::Other,
            "the tokens of the downloads are required",
        );
    };
    let tokens: Vec<&str> = text.split(',').collect();
    if !tokens.iter().all(|token| is_token(token)) {
        return answer_with_error(
            request,
            400,
            FailureKind::Other,
            "a token is 16 to 64 letters of a to z and digits",
        );
    }
    let line = Line::Downloads {
        downloads: downloads.states_of(&tokens),
    };
    answer_with_line_and_headers(
        request,
        200,
        &line,
        vec![("Cache-Control", "no-store".to_string())],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef";
    const OTHER: &str = "fedcba9876543210";

    #[test]
    fn a_token_is_lowercase_letters_and_digits_of_a_set_length() {
        assert!(is_token(TOKEN));
        assert!(is_token(&"a".repeat(64)));
        for other in [
            "",
            "0123456789abcde",
            &"a".repeat(65),
            "0123456789ABCDEF",
            "0123456789abcde/",
            "0123456789abcde,",
        ] {
            assert!(!is_token(other), "{other:?}");
        }
    }

    #[test]
    fn a_download_is_told_as_far_as_it_was_counted() {
        let downloads = Downloads::new();
        assert_eq!(downloads.states_of(&[TOKEN]), Vec::new());

        let download = downloads.follow(TOKEN);
        let state = |sent, total, state| Download {
            token: TOKEN.to_string(),
            sent,
            total,
            state,
        };
        assert_eq!(
            downloads.states_of(&[TOKEN]),
            vec![state(0, 0, DownloadState::Sending)]
        );
        download.begins(0, 9000);
        download.sent(4096);
        download.sent(4096);
        assert_eq!(
            downloads.states_of(&[TOKEN]),
            vec![state(8192, 9000, DownloadState::Sending)]
        );
        download.sent(808);
        download.is_whole();
        assert_eq!(
            downloads.states_of(&[TOKEN]),
            vec![state(9000, 9000, DownloadState::Whole)]
        );
    }

    #[test]
    fn downloads_are_told_in_the_order_asked_and_an_unknown_one_is_left_out() {
        let downloads = Downloads::new();
        downloads
            .follow(TOKEN)
            .broke("the browser stopped taking it");
        downloads.follow(OTHER).begins(100, 500);
        let told = downloads.states_of(&[OTHER, "00000000000000000000", TOKEN]);
        assert_eq!(told.len(), 2);
        assert_eq!(
            (told[0].token.as_str(), told[0].sent, told[0].total),
            (OTHER, 100, 500)
        );
        assert_eq!(
            told[1].state,
            DownloadState::Broken {
                error: "the browser stopped taking it".to_string()
            }
        );
    }

    #[test]
    fn a_token_used_again_is_about_the_newer_request() {
        let downloads = Downloads::new();
        let earlier = downloads.follow(TOKEN);
        earlier.begins(0, 9000);
        earlier.broke("the browser stopped taking it");
        let later = downloads.follow(TOKEN);
        later.begins(4096, 9000);
        // What the earlier request still says changes nothing.
        earlier.sent(1);
        let told = downloads.states_of(&[TOKEN]);
        assert_eq!(told.len(), 1);
        assert_eq!(
            (told[0].sent, &told[0].state),
            (4096, &DownloadState::Sending)
        );
    }

    #[test]
    fn only_the_newest_downloads_are_remembered() {
        let downloads = Downloads::new();
        let token_of = |number: usize| format!("{number:016}");
        for number in 0..=REMEMBERED {
            downloads.follow(&token_of(number));
        }
        assert_eq!(downloads.states_of(&[&token_of(0)]), Vec::new());
        assert_eq!(downloads.states_of(&[&token_of(1)]).len(), 1);
        assert_eq!(downloads.states_of(&[&token_of(REMEMBERED)]).len(), 1);
    }
}
