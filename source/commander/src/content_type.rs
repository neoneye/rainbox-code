//! The content type of a file, chosen by its extension alone.

/// The content type for `file_name`, by extension in any case, or `application/octet-stream`.
pub fn content_type(file_name: &str) -> &'static str {
    let extension = match file_name.rsplit_once('.') {
        Some((_, extension)) => extension.to_ascii_lowercase(),
        None => return "application/octet-stream",
    };
    match extension.as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "apng" => "image/apng",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "heic" => "image/heic",
        "jxl" => "image/jxl",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "aif" | "aiff" => "audio/aiff",
        "weba" => "audio/webm",
        "mov" | "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_browsers_play() {
        for (name, kind) in [
            ("a.m4a", "audio/mp4"),
            ("a.WAV", "audio/wav"),
            ("a.mp3", "audio/mpeg"),
            ("a.mov", "video/mp4"),
            ("a.webm", "video/webm"),
            ("a.png", "image/png"),
            ("a.svg", "image/svg+xml"),
            ("s.css", "text/css"),
            ("app.mjs", "text/javascript"),
            ("p.html", "text/html"),
            ("x", "application/octet-stream"),
        ] {
            assert_eq!(content_type(name), kind);
        }
    }
    #[test]
    fn every_listed_extension_has_a_type() {
        for extension in [
            "htm", "js", "json", "txt", "md", "xml", "pdf", "wasm", "apng", "jpg", "jpeg", "gif",
            "webp", "avif", "bmp", "ico", "tif", "tiff", "heic", "jxl", "aac", "ogg", "oga",
            "opus", "flac", "aif", "aiff", "weba", "mp4", "m4v", "ogv", "mkv", "woff", "woff2",
            "ttf", "otf",
        ] {
            let name = format!("file.{extension}");
            assert_ne!(content_type(&name), "application/octet-stream", "{name}");
        }
    }
    #[test]
    fn unknown_extension_is_a_download() {
        assert_eq!(content_type("a.zzz"), "application/octet-stream");
    }
}
