//! The table of routes: which names below the base path are which route, and the method each
//! one takes.

use crate::server::http::Method;

/// What a request is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The page.
    Page,
    /// One of the page's own files: `/static/NAME`, or `/static/vendor/NAME` for a library.
    StaticFile,
    /// `/api/list`: a directory's entries.
    ApiList,
    /// `/api/file`: a file's facts.
    ApiFile,
    /// `/api/treemap`: a directory's sizes.
    ApiTreemap,
    /// `/api/sizes`: what each item of a directory takes up.
    ApiSizes,
    /// `/api/compare`: how two directories differ.
    ApiCompare,
    /// `/api/search`: the names or the lines below a directory that have a text.
    ApiSearch,
    /// `/api/follow`: the end of a file, and what is added to it.
    ApiFollow,
    /// `/api/text`: a whole file as text, to be edited.
    ApiText,
    /// `/api/save`: a text written as the content of a file.
    ApiSave,
    /// `/api/patch`: bytes written over bytes of a file.
    ApiPatch,
    /// `/api/permissions`: who may do what with an item, and who owns it.
    ApiPermissions,
    /// `/api/insight`: what reading a file through tells about it.
    ApiInsight,
    /// `/api/run`: a page started to run.
    ApiRun,
    /// `/api/reveal`: an item shown in the file manager.
    ApiReveal,
    /// `/api/openers`: the applications that open an item.
    ApiOpeners,
    /// `/api/open`: an item opened with an application.
    ApiOpen,
    /// `/api/assess`: what moving some items to the Trash would take.
    ApiAssess,
    /// `/api/trash`: items moved to the Trash.
    ApiTrash,
    /// `/api/rename`: an item given another name.
    ApiRename,
    /// `/api/duplicate`: a copy of an item, made beside it.
    ApiDuplicate,
    /// `/api/create`: a new, empty directory or file.
    ApiCreate,
    /// `/api/symlink`: a new symlink to an item.
    ApiSymlink,
    /// `/api/survey`: what copying or moving some items to another directory would meet.
    ApiSurvey,
    /// `/api/transfer`: items copied or moved to another directory.
    ApiTransfer,
    /// `/api/upload`: a file the browser sends, written into a directory.
    ApiUpload,
    /// `/api/downloads`: how far the downloads are that the page follows.
    ApiDownloads,
    /// `/api/extract`: an archive unpacked beside it.
    ApiExtract,
    /// `/api/compress`: items packed into a new archive.
    ApiCompress,
    /// `/files/...`: a file's bytes.
    File,
}

impl Route {
    /// Every route.
    pub const ALL: [Route; 31] = [
        Route::Page,
        Route::StaticFile,
        Route::ApiList,
        Route::ApiFile,
        Route::ApiTreemap,
        Route::ApiSizes,
        Route::ApiCompare,
        Route::ApiSearch,
        Route::ApiFollow,
        Route::ApiText,
        Route::ApiSave,
        Route::ApiPatch,
        Route::ApiPermissions,
        Route::ApiInsight,
        Route::ApiRun,
        Route::ApiReveal,
        Route::ApiOpeners,
        Route::ApiOpen,
        Route::ApiAssess,
        Route::ApiTrash,
        Route::ApiRename,
        Route::ApiDuplicate,
        Route::ApiCreate,
        Route::ApiSymlink,
        Route::ApiSurvey,
        Route::ApiTransfer,
        Route::ApiUpload,
        Route::ApiDownloads,
        Route::ApiExtract,
        Route::ApiCompress,
        Route::File,
    ];

    /// Whether the route takes a POST: those that start something on this machine, and those
    /// about the items of a directory, and the one that carries the text of a file. Of all
    /// the routes only `ApiSave`, `ApiPatch`, `ApiTrash`, `ApiRename`, `ApiDuplicate`,
    /// `ApiCreate`, `ApiSymlink`, `ApiTransfer`, `ApiUpload`, `ApiExtract` and `ApiCompress` change the disk.
    pub fn takes_post(&self) -> bool {
        matches!(
            self,
            Route::ApiSave
                | Route::ApiPatch
                | Route::ApiRun
                | Route::ApiReveal
                | Route::ApiOpeners
                | Route::ApiOpen
                | Route::ApiAssess
                | Route::ApiTrash
                | Route::ApiRename
                | Route::ApiDuplicate
                | Route::ApiCreate
                | Route::ApiSymlink
                | Route::ApiSurvey
                | Route::ApiTransfer
                | Route::ApiUpload
                | Route::ApiExtract
                | Route::ApiCompress
        )
    }

    /// The method the route takes; HEAD is answered wherever GET is.
    pub fn method(&self) -> Method {
        match self {
            route if route.takes_post() => Method::Post,
            _ => Method::Get,
        }
    }

    /// The names after the route's first one: for `StaticFile` those after `static`, for
    /// `File` those after `files`; empty for a route of one name or none.
    pub fn names_after_first(names_below_base: &[String]) -> &[String] {
        names_below_base.get(1..).unwrap_or_default()
    }

    /// The route for the names below the base path (percent-decoded); `None` when there is none.
    /// The page is the base path followed by `/`, which is `[""]`, or no names at all.
    pub fn find(names_below_base: &[String]) -> Option<Route> {
        let names: Vec<&str> = names_below_base.iter().map(String::as_str).collect();
        match names.as_slice() {
            [] | [""] => Some(Route::Page),
            ["static", _] | ["static", "vendor", _] => Some(Route::StaticFile),
            ["api", "list"] => Some(Route::ApiList),
            ["api", "file"] => Some(Route::ApiFile),
            ["api", "treemap"] => Some(Route::ApiTreemap),
            ["api", "sizes"] => Some(Route::ApiSizes),
            ["api", "compare"] => Some(Route::ApiCompare),
            ["api", "search"] => Some(Route::ApiSearch),
            ["api", "follow"] => Some(Route::ApiFollow),
            ["api", "text"] => Some(Route::ApiText),
            ["api", "save"] => Some(Route::ApiSave),
            ["api", "patch"] => Some(Route::ApiPatch),
            ["api", "permissions"] => Some(Route::ApiPermissions),
            ["api", "insight"] => Some(Route::ApiInsight),
            ["api", "run"] => Some(Route::ApiRun),
            ["api", "reveal"] => Some(Route::ApiReveal),
            ["api", "openers"] => Some(Route::ApiOpeners),
            ["api", "open"] => Some(Route::ApiOpen),
            ["api", "assess"] => Some(Route::ApiAssess),
            ["api", "trash"] => Some(Route::ApiTrash),
            ["api", "rename"] => Some(Route::ApiRename),
            ["api", "duplicate"] => Some(Route::ApiDuplicate),
            ["api", "create"] => Some(Route::ApiCreate),
            ["api", "symlink"] => Some(Route::ApiSymlink),
            ["api", "survey"] => Some(Route::ApiSurvey),
            ["api", "transfer"] => Some(Route::ApiTransfer),
            ["api", "upload"] => Some(Route::ApiUpload),
            ["api", "downloads"] => Some(Route::ApiDownloads),
            ["api", "extract"] => Some(Route::ApiExtract),
            ["api", "compress"] => Some(Route::ApiCompress),
            ["files", _, ..] => Some(Route::File),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of a path given as text.
    fn names(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn seventeen_routes_take_a_post_and_the_rest_only_read_with_get() {
        let posted: Vec<Route> = Route::ALL
            .into_iter()
            .filter(|route| route.method() == Method::Post)
            .collect();
        assert_eq!(
            posted,
            [
                Route::ApiSave,
                Route::ApiPatch,
                Route::ApiRun,
                Route::ApiReveal,
                Route::ApiOpeners,
                Route::ApiOpen,
                Route::ApiAssess,
                Route::ApiTrash,
                Route::ApiRename,
                Route::ApiDuplicate,
                Route::ApiCreate,
                Route::ApiSymlink,
                Route::ApiSurvey,
                Route::ApiTransfer,
                Route::ApiUpload,
                Route::ApiExtract,
                Route::ApiCompress
            ]
        );
        for route in Route::ALL {
            if !posted.contains(&route) {
                assert_eq!(route.method(), Method::Get, "{route:?}");
            }
        }
    }

    #[test]
    fn routes_are_found() {
        assert_eq!(Route::find(&names(&[""])), Some(Route::Page));
        assert_eq!(Route::find(&[]), Some(Route::Page));
        assert_eq!(
            Route::find(&names(&["static", "x.js"])),
            Some(Route::StaticFile)
        );
        assert_eq!(Route::find(&names(&["api", "list"])), Some(Route::ApiList));
        assert_eq!(Route::find(&names(&["api", "file"])), Some(Route::ApiFile));
        assert_eq!(
            Route::find(&names(&["api", "treemap"])),
            Some(Route::ApiTreemap)
        );
        assert_eq!(
            Route::find(&names(&["api", "sizes"])),
            Some(Route::ApiSizes)
        );
        assert_eq!(
            Route::find(&names(&["api", "compare"])),
            Some(Route::ApiCompare)
        );
        assert_eq!(
            Route::find(&names(&["api", "search"])),
            Some(Route::ApiSearch)
        );
        assert_eq!(
            Route::find(&names(&["api", "follow"])),
            Some(Route::ApiFollow)
        );
        assert_eq!(Route::find(&names(&["api", "text"])), Some(Route::ApiText));
        assert_eq!(Route::find(&names(&["api", "save"])), Some(Route::ApiSave));
        assert_eq!(
            Route::find(&names(&["api", "patch"])),
            Some(Route::ApiPatch)
        );
        assert_eq!(
            Route::find(&names(&["api", "permissions"])),
            Some(Route::ApiPermissions)
        );
        assert_eq!(
            Route::find(&names(&["api", "insight"])),
            Some(Route::ApiInsight)
        );
        assert_eq!(Route::find(&names(&["api", "run"])), Some(Route::ApiRun));
        assert_eq!(
            Route::find(&names(&["api", "reveal"])),
            Some(Route::ApiReveal)
        );
        assert_eq!(
            Route::find(&names(&["api", "openers"])),
            Some(Route::ApiOpeners)
        );
        assert_eq!(Route::find(&names(&["api", "open"])), Some(Route::ApiOpen));
        assert_eq!(
            Route::find(&names(&["api", "assess"])),
            Some(Route::ApiAssess)
        );
        assert_eq!(
            Route::find(&names(&["api", "trash"])),
            Some(Route::ApiTrash)
        );
        assert_eq!(
            Route::find(&names(&["api", "rename"])),
            Some(Route::ApiRename)
        );
        assert_eq!(
            Route::find(&names(&["api", "duplicate"])),
            Some(Route::ApiDuplicate)
        );
        assert_eq!(
            Route::find(&names(&["api", "survey"])),
            Some(Route::ApiSurvey)
        );
        assert_eq!(
            Route::find(&names(&["api", "transfer"])),
            Some(Route::ApiTransfer)
        );
        assert_eq!(Route::find(&names(&["files", "a", "b"])), Some(Route::File));
        assert_eq!(Route::find(&names(&["api", "nope"])), None);
        assert_eq!(Route::find(&names(&["static"])), None);
        assert_eq!(
            Route::find(&names(&["static", "vendor", "x.js"])),
            Some(Route::StaticFile)
        );
        assert_eq!(Route::find(&names(&["static", "other", "x.js"])), None);
        assert_eq!(Route::find(&names(&["static", "vendor", "a", "b"])), None);
        assert_eq!(Route::find(&names(&["nowhere"])), None);
    }

    #[test]
    fn the_names_after_the_first_are_what_a_file_route_is_given() {
        assert_eq!(
            Route::names_after_first(&names(&["files", "a", "b"])),
            names(&["a", "b"])
        );
        assert!(Route::names_after_first(&[]).is_empty());
    }
}
