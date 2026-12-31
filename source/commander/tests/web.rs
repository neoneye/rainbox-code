//! The page's own files: the functions that need no page, run through node, and what the
//! files may hold.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

/// The component's `web/` directory.
fn web_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("web")
}

/// The value of `expression`, evaluated by node with `m` holding the exports of `web/<file>`,
/// as JSON; `None`, after a printed note, when node is not installed.
fn node_value(file: &str, expression: &str) -> Option<Value> {
    let script = web_directory().join(file);
    let script_text =
        serde_json::to_string(script.to_str().expect("a UTF-8 path")).expect("a path as JSON");
    let program =
        format!("const m = require({script_text}); console.log(JSON.stringify({expression}));");
    let output = match Command::new("node").arg("-e").arg(&program).output() {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            println!("node is not installed: the test is skipped");
            return None;
        }
        Err(error) => panic!("cannot run node: {error}"),
    };
    assert!(
        output.status.success(),
        "node failed on {expression}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(serde_json::from_slice(&output.stdout).expect("JSON from node"))
}

/// Which of the wizard's actions `actionChoices` offers in `situation` (the fields of a
/// JavaScript object) to a browser on the Commander's own machine, as `[id, available]` pairs.
fn offered(situation: &str) -> Option<Value> {
    node_value(
        "commander.js",
        &format!(
            "m.actionChoices({{{situation},onThisMachine:true}}).map(choice => [choice.id, choice.available])"
        ),
    )
}

#[test]
fn the_action_wizard_offers_what_the_panels_allow() {
    // Two listings of different directories and one item: everything.
    let Some(one_item) =
        offered("where:'files',count:1,destination:'/Users/you/other',sameDirectory:false")
    else {
        return;
    };
    assert_eq!(
        one_item,
        json!([
            ["delete", true],
            ["copy", true],
            ["move", true],
            ["reveal", true],
            ["rename", true],
            ["swap", true],
            ["paths", true],
            ["duplicate", true],
            ["sort", true],
            ["reload", true],
            ["open", true],
            ["newdir", true],
            ["newfile", true],
            ["goto", true],
            ["search", true],
            ["download", false],
            ["upload", true],
            ["extract", false],
            ["compress", true],
            ["favorites", false],
            ["sizes", true],
            ["compare", true],
            ["newtab", true],
            ["closetab", true],
            ["symlink", true],
            ["thumbnails", true]
        ])
    );
    // Several items: Reveal shows one, Rename names one, Duplicate copies one, and Open
    // opens one.
    assert_eq!(
        offered("where:'files',count:3,destination:'/Users/you/other',sameDirectory:false"),
        Some(json!([
            ["delete", true],
            ["copy", true],
            ["move", true],
            ["reveal", false],
            ["rename", false],
            ["swap", true],
            ["paths", true],
            ["duplicate", false],
            ["sort", true],
            ["reload", true],
            ["open", false],
            ["newdir", true],
            ["newfile", true],
            ["goto", true],
            ["search", true],
            ["download", false],
            ["upload", true],
            ["extract", false],
            ["compress", true],
            ["favorites", false],
            ["sizes", true],
            ["compare", true],
            ["newtab", true],
            ["closetab", true],
            ["symlink", false],
            ["thumbnails", true]
        ]))
    );
    // The other panel shows the inspector: nowhere to transfer to.
    assert_eq!(
        offered("where:'files',count:1,destination:null,sameDirectory:false"),
        Some(json!([
            ["delete", true],
            ["copy", false],
            ["move", false],
            ["reveal", true],
            ["rename", true],
            ["swap", true],
            ["paths", true],
            ["duplicate", true],
            ["sort", true],
            ["reload", true],
            ["open", true],
            ["newdir", true],
            ["newfile", true],
            ["goto", true],
            ["search", true],
            ["download", false],
            ["upload", true],
            ["extract", false],
            ["compress", true],
            ["favorites", false],
            ["sizes", true],
            ["compare", true],
            ["newtab", true],
            ["closetab", true],
            ["symlink", true],
            ["thumbnails", true]
        ]))
    );
    // Both panels list the same directory.
    assert_eq!(
        offered("where:'files',count:1,destination:'/Users/you',sameDirectory:true"),
        Some(json!([
            ["delete", true],
            ["copy", false],
            ["move", false],
            ["reveal", true],
            ["rename", true],
            ["swap", true],
            ["paths", true],
            ["duplicate", true],
            ["sort", true],
            ["reload", true],
            ["open", true],
            ["newdir", true],
            ["newfile", true],
            ["goto", true],
            ["search", true],
            ["download", false],
            ["upload", true],
            ["extract", false],
            ["compress", true],
            ["favorites", false],
            ["sizes", true],
            ["compare", true],
            ["newtab", true],
            ["closetab", true],
            ["symlink", true],
            ["thumbnails", true]
        ]))
    );
    // From the inspector: its item, and the other panel is where that item is.
    assert_eq!(
        offered("where:'inspector',count:1,destination:'/Users/you',sameDirectory:true"),
        Some(json!([
            ["delete", true],
            ["copy", false],
            ["move", false],
            ["reveal", true],
            ["rename", true],
            ["swap", true],
            ["paths", true],
            ["duplicate", true],
            ["sort", true],
            ["reload", true],
            ["open", true],
            ["newdir", true],
            ["newfile", true],
            ["goto", true],
            ["search", true],
            ["download", false],
            ["upload", true],
            ["extract", false],
            ["compress", true],
            ["favorites", false],
            ["sizes", true],
            ["compare", true],
            ["newtab", true],
            ["closetab", true],
            ["symlink", true],
            ["thumbnails", true]
        ]))
    );
    // Nothing to act on ('..' under the cursor and nothing selected): the panels can still
    // be swapped, a panel sorted and listed again, and a directory or a file made in it.
    assert_eq!(
        offered("where:'files',count:0,destination:'/Users/you/other',sameDirectory:false"),
        Some(json!([
            ["delete", false],
            ["copy", false],
            ["move", false],
            ["reveal", false],
            ["rename", false],
            ["swap", true],
            ["paths", false],
            ["duplicate", false],
            ["sort", true],
            ["reload", true],
            ["open", false],
            ["newdir", true],
            ["newfile", true],
            ["goto", true],
            ["search", true],
            ["download", false],
            ["upload", true],
            ["extract", false],
            ["compress", false],
            ["favorites", false],
            ["sizes", true],
            ["compare", true],
            ["newtab", true],
            ["closetab", true],
            ["symlink", false],
            ["thumbnails", true]
        ]))
    );
}

#[test]
fn a_directory_that_may_not_be_changed_holds_back_what_would_change_it() {
    // The items are in a directory the Commander may not write in.
    let Some(here) = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:1,destination:'/Users/you/other',sameDirectory:false,onThisMachine:true,\
           originLocked:true,destinationLocked:false})\
           .map(choice => [choice.id, choice.available, choice.why])",
    ) else {
        return;
    };
    let locked = "The Commander may not write in this directory.";
    assert_eq!(
        here,
        json!([
            ["delete", false, locked],
            ["copy", true, null],
            ["move", false, locked],
            ["reveal", true, null],
            ["rename", false, locked],
            ["swap", true, null],
            ["paths", true, null],
            ["duplicate", false, locked],
            ["sort", true, null],
            ["reload", true, null],
            ["open", true, null],
            ["newdir", false, locked],
            ["newfile", false, locked],
            ["goto", true, null],
            ["search", true, null],
            [
                "download",
                false,
                "Only a file can be downloaded, and this is not one."
            ],
            ["upload", false, locked],
            [
                "extract",
                false,
                "Extract unpacks a file whose name ends in .zip, .tgz, .tar.gz, .tar or .gz."
            ],
            ["compress", false, locked],
            [
                "favorites",
                false,
                "The page this Commander is on keeps no favorites."
            ],
            ["sizes", true, null],
            ["compare", true, null],
            ["newtab", true, null],
            ["closetab", true, null],
            // The other panel can take the link.
            ["symlink", true, null],
            ["thumbnails", true, null]
        ])
    );
    // The other panel lists such a directory: nothing can be transferred to it.
    let there = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:1,files:1,archive:true,destination:'/var',sameDirectory:false,\
           onThisMachine:true,originLocked:false,destinationLocked:true,favorites:true})\
           .filter(choice => !choice.available).map(choice => [choice.id, choice.why])",
    )
    .unwrap();
    let locked_there = "The Commander may not write in the directory of the other panel.";
    assert_eq!(
        there,
        json!([["copy", locked_there], ["move", locked_there]])
    );
    // From the inspector the directory is the one the inspected item is in.
    let from_inspector = node_value(
        "commander.js",
        "m.actionChoices({where:'inspector',count:1,destination:null,sameDirectory:false,onThisMachine:true,\
           originLocked:true})[0].why",
    )
    .unwrap();
    assert_eq!(
        from_inspector,
        json!("The Commander may not write in the directory this item is in.")
    );
    // A reason that comes first stays: nothing selected, more than one item.
    let other_reasons = node_value(
        "commander.js",
        "[0, 2].map(count => m.actionChoices({where:'files',count,destination:null,sameDirectory:false,\
           onThisMachine:true,originLocked:true})).map(choices => [choices[0].why, choices[4].why, choices[11].why])",
    )
    .unwrap();
    assert_eq!(
        other_reasons,
        json!([
            ["Nothing is selected.", "Nothing is selected.", locked],
            [
                locked,
                "Rename gives one item another name, and 2 are selected.",
                locked
            ]
        ])
    );
}

#[test]
fn a_list_is_scrolled_as_it_was_left_for_a_quarter_of_an_hour_and_else_has_the_cursor_in_the_middle(
) {
    // A list of rows 24 high with 480 in sight, left scrolled 1000 down at the time 0.
    let scroll = |left: &str, now: &str, row_top: u32| {
        node_value(
            "commander.js",
            &format!("m.scrollOnShowing({left}, {now}, {{top: {row_top}, height: 24}}, 480)"),
        )
    };
    let Some(kept_for) = node_value("commander.js", "m.SCROLL_KEPT_FOR") else {
        return;
    };
    assert_eq!(kept_for, json!(15 * 60 * 1000));
    let left = "{scrollTop: 1000, at: 0}";
    // Back after a minute, the cursor on the last row in sight: where it was left.
    assert_eq!(scroll(left, "60000", 1456), Some(json!(1000)));
    assert_eq!(scroll(left, "60000", 1000), Some(json!(1000)));
    // The same just before the quarter of an hour is over.
    assert_eq!(
        scroll(left, "m.SCROLL_KEPT_FOR - 1", 1456),
        Some(json!(1000))
    );
    // After it, the row of the cursor is in the middle: 1456 + 12 - 240.
    assert_eq!(scroll(left, "m.SCROLL_KEPT_FOR", 1456), Some(json!(1228)));
    // So it is when the cursor is not in sight where the list was left: cut
    // by the lower edge, above the upper one.
    assert_eq!(scroll(left, "60000", 1460), Some(json!(1232)));
    assert_eq!(scroll(left, "60000", 976), Some(json!(748)));
    // And in a directory the panel was not in before.
    assert_eq!(scroll("undefined", "60000", 1456), Some(json!(1228)));
    // Near the top the list cannot be scrolled above its start.
    assert_eq!(scroll("undefined", "60000", 0), Some(json!(0)));
    assert_eq!(scroll("undefined", "60000", 48), Some(json!(0)));
}

#[test]
fn a_path_typed_for_go_to_is_read_in_the_ways_it_may_be_written() {
    let Some(read) = node_value(
        "commander.js",
        "['/Users/you/notes', '  /Users/you/notes\\n', '~', '~/notes', 'notes/today', \
          '\"/Users/you/my notes\"', \"'~/notes'\", 'file:///Users/you/a%20b', 'file://localhost/tmp', \
          '', '   ', 'file:notes', 'file:///Users/you/100%'].map(m.pathTyped)",
    ) else {
        return;
    };
    assert_eq!(
        read,
        json!([
            {"from": "root", "rest": "/Users/you/notes", "why": null},
            {"from": "root", "rest": "/Users/you/notes", "why": null},
            {"from": "home", "rest": "", "why": null},
            {"from": "home", "rest": "notes", "why": null},
            {"from": "here", "rest": "notes/today", "why": null},
            {"from": "root", "rest": "/Users/you/my notes", "why": null},
            {"from": "home", "rest": "notes", "why": null},
            {"from": "root", "rest": "/Users/you/a b", "why": null},
            {"from": "root", "rest": "/tmp", "why": null},
            {"why": ""},
            {"why": ""},
            {"why": "An address of a file begins with file:/// and goes on with the path."},
            {"why": "The address has a % that is not followed by the two digits of a character."}
        ])
    );
    // The path the rest leads to: whole, without . and .., which are followed.
    let paths = node_value(
        "commander.js",
        "[['/', '/Users/you/notes'], ['/', '/Users//you/notes/'], ['/Users/you', 'notes/today'], \
          ['/Users/you', '../other/./x'], ['/Users/you', ''], ['/', '/../..'], ['/Users/you/notes.txt', '..']]\
           .map(([base, rest]) => m.pathFrom(base, rest))",
    )
    .unwrap();
    assert_eq!(
        paths,
        json!([
            "/Users/you/notes",
            "/Users/you/notes",
            "/Users/you/notes/today",
            "/Users/other/x",
            "/Users/you",
            "/",
            "/Users/you"
        ])
    );
}

#[test]
fn a_typed_name_is_looked_for_in_four_ways() {
    let Some(found) = node_value(
        "commander.js",
        "['fuzzy', 'prefix', 'infix', 'suffix'].map(mode => \
           ['com.apple.Safari.plist', 'Application Support', 'Accounts', 'Pictures', 'notes.CAP']\
           .filter(name => m.nameMatches(name, 'cap', mode)))",
    ) else {
        return;
    };
    assert_eq!(
        found,
        json!([
            // c, a and p in that order, with anything between them: appliCAtion suPport.
            ["com.apple.Safari.plist", "Application Support", "notes.CAP"],
            [],
            ["notes.CAP"],
            ["notes.CAP"]
        ])
    );
    let more = node_value(
        "commander.js",
        "[m.nameMatches('Application Support', 'APP', 'prefix'), \
          m.nameMatches('Application Support', 'app', 'suffix'), \
          m.nameMatches('Application Support', 'n S', 'infix'), \
          m.nameMatches('Application Support', 'asu', 'fuzzy'), \
          m.nameMatches('Application Support', 'usa', 'fuzzy'), \
          ...['fuzzy', 'prefix', 'infix', 'suffix'].map(mode => m.nameMatches('anything', '', mode))]",
    )
    .unwrap();
    assert_eq!(
        more,
        json!([true, false, true, true, false, true, true, true, true])
    );
}

#[test]
fn a_filter_keeps_the_files_to_a_kind_and_the_names_to_what_is_typed() {
    let rows = "[{name:'..',kind:'up'}, {name:'photos',kind:'dir'}, {name:'cat.PNG',kind:'file'}, \
                 {name:'holiday.jpeg',kind:'file'}, {name:'notes.md',kind:'file'}, {name:'data.json',kind:'file'}, \
                 {name:'README',kind:'file'}, {name:'archive.zip',kind:'file'}, {name:'pipe',kind:'other'}]";
    let shown = |filter: &str| {
        node_value(
            "commander.js",
            &format!(
                "{rows}.filter(row => m.filterLetsThrough(row, {filter})).map(row => row.name)"
            ),
        )
    };
    let Some(all) = shown("{kind:'all',mode:'fuzzy',text:''}") else {
        return;
    };
    assert_eq!(all.as_array().map(Vec::len), Some(9));
    // Directories stay, whatever the files are kept to; what is neither does not.
    assert_eq!(
        shown("{kind:'images',mode:'fuzzy',text:''}"),
        Some(json!(["..", "photos", "cat.PNG", "holiday.jpeg"]))
    );
    assert_eq!(
        shown("{kind:'text',mode:'fuzzy',text:''}"),
        Some(json!(["..", "photos", "notes.md", "data.json", "README"]))
    );
    // The typed name is looked for in directories too, and never in the row above.
    assert_eq!(
        shown("{kind:'all',mode:'fuzzy',text:'pho'}"),
        Some(json!(["..", "photos"]))
    );
    assert_eq!(
        shown("{kind:'images',mode:'prefix',text:'c'}"),
        Some(json!(["..", "cat.PNG"]))
    );
    assert_eq!(
        shown("{kind:'text',mode:'suffix',text:'.json'}"),
        Some(json!(["..", "data.json"]))
    );
    assert_eq!(
        shown("{kind:'all',mode:'infix',text:'zzz'}"),
        Some(json!([".."]))
    );
    // The picker of the filter bar lists the three kinds in this order.
    assert_eq!(
        node_value("commander.js", "m.FILTER_KINDS.map(kind => kind.id)"),
        Some(json!(["all", "images", "text"]))
    );
}

#[test]
fn an_action_that_is_not_offered_says_why() {
    let Some(choices) = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:2,destination:null,sameDirectory:false,onThisMachine:true})",
    ) else {
        return;
    };
    assert_eq!(choices[0]["why"], json!(null));
    assert_eq!(choices[0]["detail"], json!("moves to Trash"));
    let why = choices[1]["why"].as_str().expect("a reason");
    assert!(why.contains("nowhere to transfer to"), "{why}");
    assert_eq!(choices[1]["why"], choices[2]["why"]);
    assert_eq!(
        choices[3]["why"],
        json!("Reveal shows one item, and 2 are selected.")
    );
    assert_eq!(
        choices[4]["why"],
        json!("Rename gives one item another name, and 2 are selected.")
    );
    assert_eq!(
        choices[7]["why"],
        json!("Duplicate copies one item, and 2 are selected.")
    );
    assert_eq!(
        choices[10]["why"],
        json!("Open opens one item, and 2 are selected.")
    );

    let with_destination = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:2,destination:'/Users/you/other',sameDirectory:false})",
    )
    .expect("node ran a moment ago");
    assert_eq!(with_destination[1]["detail"], json!("to /Users/you/other"));
}

#[test]
fn reveal_is_for_a_browser_on_the_commanders_machine_and_is_started_without_a_page_of_its_own() {
    let Some(elsewhere) = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:1,destination:null,sameDirectory:false,\
         fileManager:'Finder',onThisMachine:false})",
    ) else {
        return;
    };
    assert_eq!(elsewhere[3]["available"], json!(false));
    let why = elsewhere[3]["why"].as_str().expect("a reason");
    assert!(why.contains("this browser is on another"), "{why}");
    assert_eq!(elsewhere[3]["detail"], json!("in Finder"));
    // Open starts an app on that machine, so it is kept to it as Reveal is.
    assert_eq!(elsewhere[10]["id"], json!("open"));
    assert_eq!(elsewhere[10]["available"], json!(false));
    let why = elsewhere[10]["why"].as_str().expect("a reason");
    assert!(why.contains("this browser is on another"), "{why}");
    // Delete, Copy and Move get a page of their own for the button that starts them, and
    // Open one for the apps to choose among. Reveal and Rename are started from the page
    // that says what they do.
    let asks_first: Vec<&Value> = elsewhere
        .as_array()
        .expect("the choices")
        .iter()
        .map(|choice| &choice["asksFirst"])
        .collect();
    assert_eq!(
        asks_first,
        [
            &json!(true),
            &json!(true),
            &json!(true),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(true),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(false),
        ]
    );
    // Rename is not kept to the Commander's own machine, as Delete is not.
    assert_eq!(elsewhere[4]["available"], json!(true));
}

#[test]
fn the_file_manager_is_named_by_where_the_browser_runs() {
    let Some(names) = node_value(
        "commander.js",
        "['Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15)', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)', \
         'Mozilla/5.0 (X11; Linux x86_64)'].map(m.fileManagerName)",
    ) else {
        return;
    };
    assert_eq!(
        names,
        json!(["Finder", "File Explorer", "the file manager"])
    );
}

#[test]
fn an_assessment_is_put_in_words_without_the_kinds_there_are_none_of() {
    let Some(words) = node_value(
        "commander.js",
        "[{directories:2,files:1340,others:1,bytes:1234567}, {directories:0,files:1,others:0,bytes:4096}, \
          {directories:0,files:0,others:0,bytes:0}].map(m.assessmentInWords)",
    ) else {
        return;
    };
    assert_eq!(
        words,
        json!([
            "2 directories, 1,340 files, 1 other item, 1.2 MB in the files",
            "1 file, 4.1 kB in the files",
            "nothing, 0 B in the files"
        ])
    );
}

#[test]
fn a_measuring_is_put_in_words_with_what_is_in_the_cloud() {
    let Some(words) = node_value(
        "commander.js",
        "[[{items:10,bytes:0,cloud_bytes:7234567,cloud_files:10,cloud_directories:0,unreadable:0}, 0.12], \
          [{items:1340,bytes:1234567,cloud_bytes:0,cloud_files:0,cloud_directories:0,unreadable:0}, 2], \
          [{items:1,bytes:4096,cloud_bytes:5000,cloud_files:1,cloud_directories:1,unreadable:2}, 0.04]]\
          .map(([tree, seconds]) => m.measuredInWords(tree, seconds))",
    ) else {
        return;
    };
    assert_eq!(
        words,
        json!([
            "0 B on the disk, 7.2 MB in the cloud (10 files) \u{2014} 10 items \u{2014} read in 0.1 s",
            "1.2 MB on the disk \u{2014} 1,340 items \u{2014} read in 2.0 s",
            "4.1 kB on the disk, 5.0 kB in the cloud (1 file) \u{2014} 1 item \u{2014} read in 0.0 s \u{2014} \
             1 directory in the cloud was not read \u{2014} 2 directories could not be read"
        ])
    );
}

#[test]
fn the_treemap_says_what_of_a_node_is_in_the_cloud() {
    let Some(value) = node_value(
        "commander-treemap.js",
        "(() => { const size = bytes => bytes + ' B'; \
          const nodes = [{n:'a.png',s:500,cloud:500}, {n:'b.png',s:500}, {n:'d',s:900,c:3,k:[],cloud:400}, \
            {n:'e',s:400,c:2,k:[],cloud:400}, {rest:4,s:20,cloud:5}]; \
          return [nodes.map(node => m.cloudShare(node, size)), nodes.map(m.isCloudFile)]; })()",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            [
                "all of it in the cloud",
                "",
                "400 B of it in the cloud",
                "all of it in the cloud",
                "5 B of it in the cloud"
            ],
            [true, false, false, false, false]
        ])
    );
}

#[test]
fn an_assessment_says_when_files_are_in_the_cloud_and_what_the_items_take_here() {
    let Some(words) = node_value(
        "commander.js",
        "[{bytes:103300000,on_disk:7139328,in_cloud:14}, {bytes:5000,on_disk:0,in_cloud:1},           {bytes:5000,on_disk:8192,in_cloud:0}].map(m.cloudInWords)",
    ) else {
        return;
    };
    assert_eq!(
        words,
        json!([
            "14 files are in the cloud, not on this disk: here the items take 7.1 MB.",
            "1 file is in the cloud, not on this disk: here the items take 0 B.",
            null
        ])
    );
}

#[test]
fn a_delete_goes_on_only_after_a_counting_that_found_nothing_in_the_way() {
    let Some(verdicts) = node_value(
        "commander.js",
        "[null, {closed:null,kept:[]}, {closed:'it is locked',kept:[]}, \
          {closed:null,kept:[{name:'a',reason:'it is locked'}]}].map(m.mayDelete)",
    ) else {
        return;
    };
    assert_eq!(verdicts, json!([false, true, false, false]));
}

#[test]
fn swap_and_copy_path_are_done_from_the_list() {
    let Some(choices) = node_value(
        "commander.js",
        "m.actionChoices({where:'inspector',count:0,destination:null,sameDirectory:false,onThisMachine:false})\
         .map(choice => [choice.id, choice.available, choice.atOnce])",
    ) else {
        return;
    };
    assert_eq!(
        choices,
        json!([
            ["delete", false, false],
            ["copy", false, false],
            ["move", false, false],
            ["reveal", false, false],
            ["rename", false, false],
            // It is about the panels, so it needs no item and no directory to transfer to.
            ["swap", true, true],
            ["paths", false, true],
            ["duplicate", false, false],
            ["sort", true, false],
            // It is about a panel, and lists it again at once.
            ["reload", true, true],
            ["open", false, false],
            // They are about the panel's directory, and ask for a name first.
            ["newdir", true, false],
            ["newfile", true, false],
            // It is about the panel's directory too, and asks for a path first.
            ["goto", true, false],
            // It is about the panel's directory, and asks first what to search for.
            ["search", true, false],
            // It hands the files to the browser at once, and needs a file for it.
            ["download", false, true],
            // It is about the panel's directory, and opens the browser's window for
            // choosing files at once.
            ["upload", true, true],
            // They are about items, and ask for a name first.
            ["extract", false, false],
            ["compress", false, false],
            // It is about where a panel is, and asks first which favorite to go to.
            ["favorites", false, false],
            ["sizes", true, true],
            ["compare", true, false],
            ["newtab", true, true],
            ["closetab", true, true],
            ["symlink", false, false],
            ["thumbnails", true, true]
        ])
    );
}

#[test]
fn copy_path_is_named_by_how_many_items_there_are() {
    let Some(named) = node_value(
        "commander.js",
        "[0, 1, 3].map(count => m.actionChoices({where:'files',count,destination:null,sameDirectory:false})[6])\
         .map(choice => [choice.label, choice.detail, choice.why])",
    ) else {
        return;
    };
    assert_eq!(
        named,
        json!([
            ["Copy path", "to the clipboard", "Nothing is selected."],
            ["Copy path", "to the clipboard", null],
            ["Copy paths", "to the clipboard, one to a line", null]
        ])
    );
    let said = node_value(
        "commander.js",
        "[['notes.txt'], ['a', 'b', 'c']].map(m.copiedInWords)",
    )
    .expect("node ran a moment ago");
    assert_eq!(
        said,
        json!([
            "Copied the path of notes.txt to the clipboard.",
            "Copied 3 paths to the clipboard."
        ])
    );
}

#[test]
fn a_new_name_is_checked_before_it_is_asked_for() {
    let Some(checks) = node_value(
        "commander.js",
        "['', 'a.txt', 'b/c', '/c', '.', '..', 'b.txt', 'A.txt', 'c.txt', ' c.txt']\
         .map(typed => m.renameCheck('a.txt', typed, ['a.txt', 'b.txt', 'folder']))\
         .map(check => [check.ok, check.why])",
    ) else {
        return;
    };
    assert_eq!(
        checks,
        json!([
            // Nothing typed, and the name it has: nothing to do, and nothing to say.
            [false, null],
            [false, null],
            [false, "A name cannot contain a slash."],
            [false, "A name cannot contain a slash."],
            [false, ". is not a name an item can have."],
            [false, ".. is not a name an item can have."],
            [false, "There is already an item called b.txt here."],
            // Other capitals and other spaces are other names.
            [true, null],
            [true, null],
            [true, null]
        ])
    );
}

#[test]
fn a_copy_is_offered_a_name_that_no_item_has() {
    let Some(names) = node_value(
        "commander.js",
        "[['notes.txt', false, []], ['notes.txt', false, ['notes copy.txt']], \
          ['notes.txt', false, ['notes copy.txt', 'notes copy 2.txt']], ['folder', true, []], \
          ['my.folder', true, ['my.folder copy']], ['.gitignore', false, []], ['README', false, []], \
          ['big', true, ['big copy.partial']]]\
         .map(([name, isDirectory, taken]) => m.duplicateName(name, isDirectory, taken))",
    ) else {
        return;
    };
    assert_eq!(
        names,
        json!([
            "notes copy.txt",
            "notes copy 2.txt",
            "notes copy 3.txt",
            "folder copy",
            "my.folder copy 2",
            ".gitignore copy",
            "README copy",
            "big copy 2"
        ])
    );
    // For the name of a copy the item's own name is taken like any other.
    let own = node_value(
        "commander.js",
        "m.renameCheck('', 'notes.txt', ['notes.txt']).why",
    )
    .expect("node ran a moment ago");
    assert_eq!(
        own,
        json!("There is already an item called notes.txt here.")
    );
}

#[test]
fn the_field_for_a_new_name_opens_with_the_part_before_the_ending_selected() {
    let Some(lengths) = node_value(
        "commander.js",
        "[['notes.txt', false], ['archive.tar.gz', false], ['.gitignore', false], ['README', false], \
          ['my.folder', true]].map(([name, isDirectory]) => m.stemLength(name, isDirectory))",
    ) else {
        return;
    };
    assert_eq!(lengths, json!([5, 11, 10, 6, 9]));
}

/// The selection `selectRange` gives over the rows `..`, a, b, c and d, sorted. With
/// `through` the cursor's row is taken as well.
fn selected(base: &[&str], anchor: u32, cursor: u32, on: bool, through: bool) -> Option<Value> {
    let base = serde_json::to_string(base).expect("names as JSON");
    node_value(
        "commander.js",
        &format!(
            "[...m.selectRange(new Set({base}),[null,'a','b','c','d'],{anchor},{cursor},{on},{through})].sort()"
        ),
    )
}

#[test]
fn shift_with_an_arrow_key_selects_the_row_the_cursor_leaves() {
    // One press down from a: a alone, and the cursor is on b.
    let Some(one_press) = selected(&[], 1, 2, true, false) else {
        return;
    };
    assert_eq!(one_press, json!(["a"]));
    // Two more: one row at a press.
    assert_eq!(selected(&[], 1, 3, true, false), Some(json!(["a", "b"])));
    assert_eq!(
        selected(&[], 1, 4, true, false),
        Some(json!(["a", "b", "c"]))
    );
    // Back by one undoes one, and back where Shift went down nothing is selected.
    assert_eq!(selected(&[], 1, 2, true, false), Some(json!(["a"])));
    assert_eq!(selected(&[], 1, 1, true, false), Some(json!([])));
    // Upwards from c: c alone, then c and b; d was selected before and stays.
    assert_eq!(selected(&["d"], 3, 2, true, false), Some(json!(["c", "d"])));
    assert_eq!(
        selected(&["d"], 3, 1, true, false),
        Some(json!(["b", "c", "d"]))
    );
    // Deselecting goes the same way: one press, one row.
    assert_eq!(
        selected(&["a", "b", "c"], 1, 2, false, false),
        Some(json!(["b", "c"]))
    );
    assert_eq!(
        selected(&["a", "b", "c"], 1, 3, false, false),
        Some(json!(["c"]))
    );
    // Never '..': up from a, the cursor comes to it, and a is what was left.
    assert_eq!(selected(&[], 1, 0, true, false), Some(json!(["a"])));
}

#[test]
fn a_shift_click_selects_through_the_row_that_is_clicked() {
    let Some(grown) = selected(&[], 1, 3, true, true) else {
        return;
    };
    assert_eq!(grown, json!(["a", "b", "c"]));
    assert_eq!(selected(&[], 1, 2, true, true), Some(json!(["a", "b"])));
    // On the row where Shift went down: that row, as at the end of the list,
    // where the cursor cannot leave the last row.
    assert_eq!(selected(&[], 4, 4, true, true), Some(json!(["d"])));
    // Upwards, keeping d.
    assert_eq!(
        selected(&["d"], 2, 1, true, true),
        Some(json!(["a", "b", "d"]))
    );
    assert_eq!(
        selected(&["a", "b", "c"], 1, 2, false, true),
        Some(json!(["c"]))
    );
    // Never '..'.
    assert_eq!(selected(&[], 1, 0, true, true), Some(json!(["a"])));
}

#[test]
fn hex_rows() {
    let Some(rows) = node_value(
        "commander.js",
        "m.hexRows(Uint8Array.from([...Array(15).fill(65),10,255]),16)",
    ) else {
        return;
    };
    let expected = format!(
        "00000010  41 41 41 41 41 41 41 41  41 41 41 41 41 41 41 0a  AAAAAAAAAAAAAAA.\n\
         00000020  ff {} {} .\n",
        "   ".repeat(7),
        "   ".repeat(8)
    );
    assert_eq!(rows, json!(expected));
}

#[test]
fn the_drawing_before_a_name_tells_what_the_row_is() {
    let Some(drawings) = node_value(
        "commander.js",
        "[{kind:'up',name:'..'}, {kind:'dir',name:'photos.zip'}, {kind:'file',name:'a.PNG'}, \
          {kind:'file',name:'tone.wav'}, {kind:'file',name:'clip.mp4'}, {kind:'file',name:'all.tar.gz'}, \
          {kind:'file',name:'notes.txt'}, {kind:'file',name:'.zip'}, {kind:'fifo',name:'a.png'}]\
         .map(row => m.iconOf(row))",
    ) else {
        return;
    };
    assert_eq!(
        drawings,
        // A directory is a directory whatever its name ends in, a name that is nothing but
        // the ending of an archive is no archive, and what is no file is not told by its name.
        json!(["up", "dir", "image", "audio", "video", "archive", "file", "file", "file"])
    );
}

#[test]
fn mode_and_size() {
    let mode = |name: &str, data: &str| {
        let name = serde_json::to_string(name).expect("a name as JSON");
        node_value(
            "commander.js",
            &format!("m.defaultMode({name},Uint8Array.from({data}))"),
        )
    };
    let Some(markdown) = mode("README.md", "[35, 32]") else {
        return;
    };
    assert_eq!(markdown, json!("markdown"));
    assert_eq!(mode("a.py", "[35, 32]"), Some(json!("raw")));
    assert_eq!(mode("a.md", "[35, 0]"), Some(json!("hex")));
    assert_eq!(mode("index.html", "[60]"), Some(json!("html")));
    assert_eq!(mode("A.HTM", "[60]"), Some(json!("html")));
    assert_eq!(mode("a.PNG", "[137, 0]"), Some(json!("image")));
    assert_eq!(mode("a.svg", "[60]"), Some(json!("image")));
    assert_eq!(mode("a.mp3", "[73]"), Some(json!("audio")));
    assert_eq!(mode("png", "[60]"), Some(json!("raw")));
    assert_eq!(mode("a.mp4", "[0]"), Some(json!("video")));
    assert_eq!(mode("a.MOV", "[0]"), Some(json!("video")));
    assert_eq!(mode("a.ts", "[60]"), Some(json!("raw")));
    assert_eq!(
        node_value("commander.js", "[0,999,1000,999999,null].map(m.formatSize)"),
        Some(json!(["0 B", "999 B", "1.0 kB", "1.0 MB", ""]))
    );
}

#[test]
fn squarify_fills_the_rectangle() {
    let Some(value) = node_value(
        "commander-treemap.js",
        "[m.squarify([{s:1},{s:6},{s:3},{s:0}], 0, 0, 100, 50), m.kindOf('a.PNG')[0], m.kindOf('x')[0]]",
    ) else {
        return;
    };
    let boxes = value[0].as_array().expect("the boxes");
    let sizes: Vec<u64> = boxes
        .iter()
        .map(|placed| placed["node"]["s"].as_u64().expect("a size"))
        .collect();
    assert_eq!(sizes, [6, 3, 1]);
    let areas: Vec<i64> = boxes
        .iter()
        .map(|placed| {
            let width = placed["w"].as_f64().expect("a width");
            let height = placed["h"].as_f64().expect("a height");
            (width * height).round() as i64
        })
        .collect();
    assert_eq!(areas, [3000, 1500, 500]);
    assert_eq!(value[1], json!("image"));
    assert_eq!(value[2], json!("other"));
}

#[test]
fn the_last_line_of_an_answer_is_its_result() {
    let Some(last) = node_value(
        "commander.js",
        r#"m.lastLine('{"type":"waiting","seconds":1}\n{"type":"listing","path":"/"}\n')"#,
    ) else {
        return;
    };
    assert_eq!(last, json!({"type": "listing", "path": "/"}));
    assert_eq!(
        node_value("commander.js", "m.lastLine('')"),
        Some(Value::Null)
    );
}

#[test]
fn an_answer_without_a_result_is_no_answer() {
    let result = |text: &str| {
        let text = serde_json::to_string(text).expect("a text as JSON");
        node_value("commander.js", &format!("m.resultOf({text})"))
    };
    let Some(listing) = result(
        "{\"type\":\"waiting\",\"seconds\":0.25}\n{\"type\":\"waiting\",\"seconds\":0.5}\n\
         {\"type\":\"listing\",\"path\":\"/\"}\n",
    ) else {
        return;
    };
    assert_eq!(listing, json!({"type": "listing", "path": "/"}));
    let no_answer = json!({
        "type": "error",
        "kind": "other",
        "error": "no answer from the Commander's server",
    });
    assert_eq!(
        result("{\"type\":\"waiting\",\"seconds\":0.25}\n{\"type\":\"waiting\",\"seconds\":0.5}\n"),
        Some(no_answer.clone())
    );
    assert_eq!(
        result("{\"type\":\"progress\",\"items\":3,\"bytes\":4096}\n"),
        Some(no_answer.clone())
    );
    assert_eq!(result(""), Some(no_answer));
}

#[test]
fn a_refusal_of_the_host_is_shown_as_its_text() {
    let answer = |status: u16, text: &str| {
        let text = serde_json::to_string(text).expect("a text as JSON");
        node_value("commander.js", &format!("m.answerOf({status},{text})"))
    };
    let Some(not_ready) = answer(503, "The Commander is not ready yet.\n") else {
        return;
    };
    assert_eq!(
        not_ready,
        json!({"type": "error", "kind": "other", "error": "The Commander is not ready yet."})
    );
    let long = "x".repeat(300);
    assert_eq!(
        answer(403, &long),
        Some(json!({"type": "error", "kind": "other", "error": "x".repeat(200)}))
    );
    assert_eq!(
        answer(403, "<b>no</b>"),
        Some(json!({"type": "error", "kind": "other", "error": "<b>no</b>"}))
    );
    assert_eq!(
        answer(400, ""),
        Some(
            json!({"type": "error", "kind": "other", "error": "no answer from the Commander's server"})
        )
    );
}

#[test]
fn an_answer_in_lines_is_its_result_whatever_its_status() {
    let answer = |status: u16, text: &str| {
        let text = serde_json::to_string(text).expect("a text as JSON");
        node_value("commander.js", &format!("m.answerOf({status},{text})"))
    };
    let refused = "{\"type\":\"error\",\"kind\":\"permission_denied\",\"error\":\"no\"}\n";
    let Some(line) = answer(403, refused) else {
        return;
    };
    assert_eq!(
        line,
        json!({"type": "error", "kind": "permission_denied", "error": "no"})
    );
    assert_eq!(
        answer(200, "{\"type\":\"listing\",\"path\":\"/\"}\n"),
        Some(json!({"type": "listing", "path": "/"}))
    );
    assert_eq!(
        answer(200, "not a line"),
        Some(
            json!({"type": "error", "kind": "other", "error": "no answer from the Commander's server"})
        )
    );
}

/// Every file under `directory`, the `vendor` directory left out.
fn files_outside_vendor(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).expect("read the web directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "vendor") {
                files.extend(files_outside_vendor(&path));
            }
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_page_fetches_nothing_from_elsewhere() {
    let files = files_outside_vendor(&web_directory());
    assert!(files.iter().any(|file| file.ends_with("commander.js")));
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a text file");
        // The address of a file on this machine, which Go to reads a path out of, is no
        // other site.
        // Neither is the name of the kind of element a drawing is made of.
        let rest = text
            .replace("http://disk", "")
            .replace("http://www.w3.org/2000/svg", "")
            .replace(r"/^https?:\/\//i", "")
            .replace("file:///", "");
        assert!(
            !rest.contains("://"),
            "{} names another site",
            file.display()
        );
    }
}

#[test]
fn vendored_files_match_their_checksums() {
    let vendor = web_directory().join("vendor");
    let versions = std::fs::read_to_string(vendor.join("VERSIONS")).expect("read VERSIONS");
    let lines: Vec<&str> = versions.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(lines.len(), 3, "{versions}");
    for line in lines {
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            fields.len(),
            4,
            "file, version, address and SHA-256: {line}"
        );
        let (file, recorded) = (fields[0], fields[3]);
        let output = match Command::new("shasum")
            .args(["-a", "256"])
            .arg(vendor.join(file))
            .output()
        {
            Ok(output) => output,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                println!("shasum is not installed: the test is skipped");
                return;
            }
            Err(error) => panic!("cannot run shasum: {error}"),
        };
        assert!(output.status.success(), "shasum failed on {file}");
        let checksum = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            checksum.split_whitespace().next(),
            Some(recorded),
            "{file} is not the file that was recorded"
        );
    }
}

/// The names of a listing in the order called `order`. The listing is as the Commander
/// gives it: directories first, each group in name order.
fn names_sorted(order: &str) -> Option<Value> {
    node_value(
        "commander.js",
        &format!(
            "m.sortEntries([\
               {{name: 'beta', kind: 'dir', size: null, mtime: 300}}, \
               {{name: 'old.d', kind: 'dir', size: null, mtime: 100}}, \
               {{name: 'zeta', kind: 'dir', size: null, mtime: 300}}, \
               {{name: '.hidden', kind: 'file', size: 5, mtime: 200}}, \
               {{name: 'Makefile', kind: 'file', size: 70, mtime: 400}}, \
               {{name: 'apple.txt', kind: 'file', size: 70, mtime: 200}}, \
               {{name: 'gone', kind: 'other', size: null, mtime: null}}, \
               {{name: 'photo.JPG', kind: 'file', size: 900, mtime: 100}}, \
               {{name: 'report.md', kind: 'file', size: 0, mtime: 400}}, \
               {{name: 'zebra.txt', kind: 'file', size: 30, mtime: 500}}], '{order}')\
             .map(entry => entry.name)"
        ),
    )
}

#[test]
fn a_listing_is_sorted_by_name_date_size_or_extension_with_name_settling_a_tie() {
    let Some(by_name) = names_sorted("name") else {
        return;
    };
    let sorted = |order: &str| names_sorted(order).expect("node ran a moment ago");
    // By name: as the Commander lists it.
    assert_eq!(
        by_name,
        json!([
            "beta",
            "old.d",
            "zeta",
            ".hidden",
            "Makefile",
            "apple.txt",
            "gone",
            "photo.JPG",
            "report.md",
            "zebra.txt"
        ])
    );
    // By date: the newest first, the directories among themselves too; an item whose
    // date is not known comes last.
    assert_eq!(
        sorted("date"),
        json!([
            "beta",
            "zeta",
            "old.d",
            "zebra.txt",
            "Makefile",
            "report.md",
            ".hidden",
            "apple.txt",
            "photo.JPG",
            "gone"
        ])
    );
    // By size: the largest file first. Directories have no size and stay in name order.
    assert_eq!(
        sorted("size"),
        json!([
            "beta",
            "old.d",
            "zeta",
            "photo.JPG",
            "Makefile",
            "apple.txt",
            "zebra.txt",
            ".hidden",
            "report.md",
            "gone"
        ])
    );
    // By extension: files without one first, then a to z without regard to capitals.
    // A directory's name has no extension, whatever dots are in it.
    assert_eq!(
        sorted("extension"),
        json!([
            "beta",
            "old.d",
            "zeta",
            ".hidden",
            "Makefile",
            "gone",
            "photo.JPG",
            "report.md",
            "apple.txt",
            "zebra.txt"
        ])
    );
    // An order that is not known leaves the listing as it is.
    assert_eq!(sorted("color"), by_name);
}

#[test]
fn an_extension_is_what_follows_the_last_dot() {
    let Some(extensions) = node_value(
        "commander.js",
        "['notes.txt', 'Photo.JPG', 'archive.tar.gz', 'Makefile', '.gitignore', '.config.yml', 'ends.']\
         .map(m.extensionOf)",
    ) else {
        return;
    };
    assert_eq!(extensions, json!(["txt", "jpg", "gz", "", "", "yml", ""]));
    let orders = node_value("commander.js", "m.SORT_ORDERS.map(order => order.id)")
        .expect("node ran a moment ago");
    assert_eq!(orders, json!(["name", "date", "size", "extension"]));
}

#[test]
fn a_survey_is_put_in_words_and_lets_a_copy_go_on_only_with_nothing_in_the_way() {
    let Some(said) = node_value(
        "commander.js",
        "[{directories:2,files:40,links:1,bytes:1200000},{directories:0,files:1,links:0,bytes:10},\
          {directories:0,files:0,links:0,bytes:0}].map(m.surveyInWords)",
    ) else {
        return;
    };
    assert_eq!(
        said,
        json!([
            "2 directories, 40 files, 1 link, 1.2 MB",
            "1 file, 10 B",
            "nothing, 0 B"
        ])
    );
    let verdicts = node_value(
        "commander.js",
        "[null, {refused:[]}, {refused:[{what:'x',count:0,examples:[]}]}].map(m.mayTransfer)",
    )
    .unwrap();
    assert_eq!(verdicts, json!([false, true, false]));
}

#[test]
fn the_time_left_is_judged_by_the_speed_of_the_last_moments() {
    let Some(seconds) = node_value(
        "commander.js",
        "[\
           m.secondsLeft([], 100),\
           m.secondsLeft([{at:0,bytes:0}], 100),\
           m.secondsLeft([{at:0,bytes:0},{at:500,bytes:50}], 100),\
           m.secondsLeft([{at:0,bytes:40},{at:2000,bytes:40}], 100),\
           m.secondsLeft([{at:0,bytes:0},{at:2000,bytes:4000000}], 52000000),\
           m.secondsLeft([{at:1000,bytes:10},{at:2000,bytes:20},{at:3000,bytes:90}], 100),\
           m.secondsLeft([{at:0,bytes:0},{at:2000,bytes:120}], 100)\
         ]",
    ) else {
        return;
    };
    // Unknown before two moments a second apart, and while nothing moves.
    assert_eq!(seconds, json!([null, null, null, null, 24, 0.25, 0]));
    let said = node_value(
        "commander.js",
        "[0, 4.9, 5, 21, 54, 55, 200, 3599, 7300, 7800].map(m.timeLeftInWords)",
    )
    .unwrap();
    assert_eq!(
        said,
        json!([
            "a few seconds left",
            "a few seconds left",
            "about 5 s left",
            "about 25 s left",
            "about 55 s left",
            "about 1 min left",
            "about 3 min left",
            "about 1 h left",
            "about 2 h 2 min left",
            "about 2 h 10 min left"
        ])
    );
}

#[test]
fn a_copy_says_how_much_is_done_and_how_much_is_to_go() {
    let Some(said) = node_value(
        "commander.js",
        "[\
           m.transferInWords(false, {items:3,bytes:12000000}, {items:6,bytes:52400000}, 20),\
           m.transferInWords(true, {items:0,bytes:0}, {items:1,bytes:2000}, null),\
           m.transferInWords(true, {items:2,bytes:0}, {items:3,bytes:0}, null),\
           m.transferInWords(false, {items:9,bytes:999}, {items:6,bytes:500}, 0)\
         ]",
    ) else {
        return;
    };
    assert_eq!(
        said,
        json!([
            "Copied 12.0 MB of 52.4 MB, 40.4 MB to go \u{b7} 3 of 6 items \u{b7} about 20 s left",
            "Moved 0 B of 2.0 kB, 2.0 kB to go \u{b7} 0 of 1 item",
            // A renaming copies no bytes, and is counted in items.
            "Moved 2 of 3 items",
            // Never more than there is.
            "Copied 500 B of 500 B, 0 B to go \u{b7} 6 of 6 items \u{b7} a few seconds left"
        ])
    );
    let fractions = node_value(
        "commander.js",
        "[\
           m.transferFraction({items:1,bytes:25}, {items:9,bytes:100}),\
           m.transferFraction({items:1,bytes:0}, {items:4,bytes:0}),\
           m.transferFraction({items:0,bytes:0}, {items:0,bytes:0}),\
           m.transferFraction({items:9,bytes:300}, {items:9,bytes:100})\
         ]",
    )
    .unwrap();
    assert_eq!(fractions, json!([0.25, 0.25, 0, 1]));
}

#[test]
fn a_line_that_says_how_much_there_is_in_all_is_no_answer() {
    let Some(result) = node_value(
        "commander.js",
        "m.resultOf('{\"type\":\"total\",\"items\":6,\"bytes\":10}\\n').error",
    ) else {
        return;
    };
    assert_eq!(result, json!("no answer from the Commander's server"));
}

#[test]
fn only_digits_are_keys_of_the_wizards_choices_and_the_tenth_has_the_key_0() {
    let Some(keys) = node_value(
        "commander.js",
        "[[0, 1, 8, 9, 10, 11].map(m.keyOfChoice), \
          ['1', '2', '9', '0', 'o', 'O', 'a', ' ', '', '10', 'Enter'].map(m.choiceOfKey)]",
    ) else {
        return;
    };
    assert_eq!(
        keys,
        json!([
            ["1", "2", "9", "0", "", ""],
            [0, 1, 8, 9, -1, -1, -1, -1, -1, -1, -1]
        ])
    );
    // The first ten choices have a key that leads back to them; those after them have none.
    let round_trip = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:1,destination:'/a',sameDirectory:false})\
         .map((choice, index) => m.choiceOfKey(m.keyOfChoice(index)) === index)",
    )
    .unwrap();
    assert_eq!(
        round_trip,
        json!([
            true, true, true, true, true, true, true, true, true, true, false, false, false, false,
            false, false, false, false, false, false, false, false, false, false, false, false
        ])
    );
}

/// The names of the wizard's actions, for one item, that have the letters of `typed` in
/// their order.
fn actions_with_letters(typed: &str) -> Option<Value> {
    node_value(
        "commander.js",
        &format!(
            "m.actionChoices({{where:'files',count:1,destination:'/a',sameDirectory:false}})\
             .map(choice => choice.label).filter(label => m.hasLettersInOrder(label, '{typed}'))"
        ),
    )
}

#[test]
fn typed_letters_narrow_the_wizards_list_to_the_names_that_have_them_in_order() {
    // Three letters e, with whatever between them: only Delete has them.
    let Some(with_three) = actions_with_letters("eee") else {
        return;
    };
    assert_eq!(with_three, json!(["Delete"]));
    // Each letter narrows further.
    assert_eq!(
        actions_with_letters("e"),
        Some(json!([
            "Delete",
            "Move",
            "Reveal",
            "Rename",
            "Duplicate",
            "Reload",
            "Open",
            "New directory",
            "New file",
            "Search",
            "Extract",
            "Compress",
            "Favorites",
            "Size bars",
            "Compare",
            "New tab",
            "Close tab",
            "Create symlink"
        ]))
    );
    assert_eq!(
        actions_with_letters("ee"),
        Some(json!([
            "Delete",
            "Reveal",
            "Rename",
            "New directory",
            "New file",
            "Create symlink"
        ]))
    );
    assert_eq!(
        actions_with_letters("new"),
        Some(json!(["New directory", "New file", "New tab"]))
    );
    assert_eq!(actions_with_letters("nf"), Some(json!(["New file"])));
    // The order counts, the case does not, and a space in a name is passed over.
    assert_eq!(
        actions_with_letters("op"),
        Some(json!(["Copy", "Copy path", "Open", "Compress", "Compare"]))
    );
    assert_eq!(actions_with_letters("po"), Some(json!(["Upload"])));
    assert_eq!(actions_with_letters("nepo"), Some(json!([])));
    assert_eq!(actions_with_letters("dow"), Some(json!(["Download"])));
    assert_eq!(actions_with_letters("OPEN"), Some(json!(["Open"])));
    assert_eq!(actions_with_letters("cpth"), Some(json!(["Copy path"])));
    assert_eq!(actions_with_letters("x"), Some(json!(["Extract"])));
    assert_eq!(actions_with_letters("q"), Some(json!([])));
    // Nothing typed leaves every action.
    let all = actions_with_letters("").unwrap();
    assert_eq!(all.as_array().map(Vec::len), Some(26));
}

#[test]
fn a_letter_of_any_alphabet_is_typed_and_no_other_key() {
    let Some(letters) = node_value(
        "commander.js",
        "['e', 'E', 'æ', 'я', '1', ' ', '.', 'Enter', 'Backspace', ''].map(m.isLetterKey)",
    ) else {
        return;
    };
    assert_eq!(
        letters,
        json!([true, true, true, true, false, false, false, false, false, false])
    );
}

#[test]
fn a_time_is_told_with_how_long_ago_it_was_in_the_largest_whole_unit() {
    // Seconds before the time it is told at, or after it when negative.
    let Some(told) = node_value(
        "commander.js",
        "[0, 59, 60, 119, 3599, 3600, 5400, 86399, 86400, 2 * 86400, 30 * 86400, 31 * 86400, \
          364 * 86400, 366 * 86400, 400 * 86400, 5660 * 86400, -30, -90, -3 * 86400]\
         .map(ago => m.timeAgo(946684800 - ago, 946684800))",
    ) else {
        return;
    };
    assert_eq!(
        told,
        json!([
            "just now",
            "just now",
            "1 minute ago",
            "1 minute ago",
            "59 minutes ago",
            "1 hour ago",
            "1 hour ago",
            "23 hours ago",
            "1 day ago",
            "2 days ago",
            "30 days ago",
            "1 month ago",
            "11 months ago",
            "1 year ago",
            "1 year ago",
            "15 years ago",
            "just now",
            "in 1 minute",
            "in 3 days"
        ])
    );
}

#[test]
fn the_inspector_says_what_a_symlink_points_at_and_tells_its_times_apart() {
    // A directory: what it is, and its two times.
    let Some(directory) = node_value(
        "commander.js",
        "(row => [m.kindInWords(row), m.timeFacts(row)])\
         ({kind:'dir',mtime:915148800,created:915148700,link:null,broken:false})",
    ) else {
        return;
    };
    assert_eq!(
        directory,
        json!([
            "directory",
            [["Created", 915148700], ["Modified", 915148800]]
        ])
    );

    // A symlink to a directory: the symlink's own times, then those of the directory.
    let to_directory = node_value(
        "commander.js",
        "(row => [m.kindInWords(row), m.timeFacts(row)])\
         ({kind:'dir',mtime:915148800,created:915148700,link:'docs',broken:false,\
           link_times:{mtime:915149900,created:915149000}})",
    )
    .unwrap();
    assert_eq!(
        to_directory,
        json!([
            "symlink to directory",
            [
                ["Symlink created", 915149000],
                ["Symlink modified", 915149900],
                ["Target created", 915148700],
                ["Target modified", 915148800]
            ]
        ])
    );

    // A symlink that points at nothing has only its own times; its row carries them too.
    let to_nothing = node_value(
        "commander.js",
        "(row => [m.kindInWords(row), m.timeFacts(row)])\
         ({kind:'other',mtime:915149900,created:915149000,link:'missing',broken:true,\
           link_times:{mtime:915149900,created:915149000}})",
    )
    .unwrap();
    assert_eq!(
        to_nothing,
        json!([
            "symlink to something that is missing",
            [
                ["Symlink created", 915149000],
                ["Symlink modified", 915149900]
            ]
        ])
    );

    // The other kinds, and times that were not given: a system that does not keep when an
    // item was made, and the row of the directory above, which has no times at all.
    let others = node_value(
        "commander.js",
        "[m.kindInWords({kind:'other',link:null,broken:false}), \
          m.kindInWords({kind:'other',link:'pipe',broken:false}), \
          m.kindInWords({kind:'other',special:'pipe',link:null,broken:false}), \
          m.kindInWords({kind:'other',special:'character_device',link:'/dev/null',broken:false}), \
          m.kindInWords({kind:'other',special:'block_device',link:null,broken:false}), \
          m.kindInWords({kind:'other',special:'socket',link:null,broken:false}), \
          m.kindInWords({kind:'other',special:'toString',link:null,broken:false}), \
          m.kindInWords({kind:'file',link:'notes.txt',broken:false}), \
          m.timeFacts({kind:'dir',mtime:0,link:null,broken:false}), \
          m.timeFacts({kind:'dir',mtime:915148800,link:'docs',broken:false,link_times:{mtime:915149900}}), \
          m.timeFacts({kind:'up'})]",
    )
    .unwrap();
    assert_eq!(
        others,
        json!([
            "special file",
            "symlink to special file",
            "pipe",
            "symlink to character device",
            "block device",
            "socket",
            "special file",
            "symlink to file",
            [["Modified", 0]],
            [
                ["Symlink modified", 915149900],
                ["Target modified", 915148800]
            ],
            []
        ])
    );
}

#[test]
fn the_kept_mode_for_files_is_info_the_bytes_or_each_file_as_what_it_is() {
    // What a choice keeps: info as itself; raw and hex as themselves when the file would
    // open as something else; everything else, and the mode the file opens in anyway,
    // as preview.
    let Some(kept) = node_value(
        "commander.js",
        "[['info','raw'], ['info','image'], ['raw','markdown'], ['hex','raw'], ['raw','image'], \
          ['raw','raw'], ['hex','hex'], ['markdown','markdown'], ['markdown','raw'], ['html','html'], \
          ['run','html'], ['image','image'], ['audio','audio'], ['video','video']]\
         .map(([mode, usual]) => m.fileModeToKeep(mode, usual))",
    ) else {
        return;
    };
    assert_eq!(
        kept,
        json!([
            "info", "info", "raw", "hex", "raw", "preview", "preview", "preview", "preview",
            "preview", "preview", "preview", "preview", "preview"
        ])
    );

    // What the next file opens in: the kept mode, and for preview its own.
    let shown = node_value(
        "commander.js",
        "[['info','image'], ['raw','image'], ['hex','markdown'], ['preview','image'], \
          ['preview','raw'], ['preview','hex'], ['preview','html']]\
         .map(([kept, usual]) => m.fileModeToShow(kept, usual))",
    )
    .unwrap();
    assert_eq!(
        shown,
        json!(["info", "raw", "hex", "image", "raw", "hex", "html"])
    );
}

#[test]
fn the_picker_says_auto_for_a_file_shown_as_what_it_is() {
    // The mode shown, the mode the file opens in by itself, and the kept mode for files.
    let Some(said) = node_value(
        "commander.js",
        "[['image','image','preview'], ['hex','image','hex'], ['raw','raw','preview'], \
          ['raw','raw','raw'], ['markdown','raw','preview'], ['run','html','preview'], \
          ['info','image','info'], ['insight','markdown','insight'], ['follow','raw','hex'], \
          ['follow','raw','preview'], ['insight','image','insight'], ['raw','raw','insight'], \
          [null,null,'preview'], [null,null,'hex'], [null,null,'insight'], [null,null,'info']]\
         .map(([mode, usual, kept]) => m.pickerChoice(mode, usual, kept))\
         .map(choice => [choice.auto, m.pickerChoiceInWords(choice)])",
    ) else {
        return;
    };
    assert_eq!(
        said,
        json!([
            [true, "auto · image"],
            [false, "hex"],
            [true, "auto · raw"],
            // Raw is kept, so the next file is shown as text whatever it is: no auto.
            [false, "raw"],
            [false, "markdown"],
            [false, "run"],
            // The info is shown, which is no row of the picker: what the file would be shown as.
            [true, "auto · image"],
            // Follow and insight are rows of the picker, and never what a file opens in by
            // itself.
            [false, "insight"],
            [false, "follow"],
            [false, "follow"],
            [false, "insight"],
            // A file that cannot be read is shown in raw while insight is kept: no auto.
            [false, "raw"],
            // Before the file is read.
            [true, "auto"],
            [false, "hex"],
            [false, "insight"],
            [true, "auto"]
        ])
    );

    // Every mode of the picker is one the keys know, follow and insight the last of them,
    // and info is not among them.
    let modes = node_value("commander.js", "m.PICKER_MODES").unwrap();
    assert_eq!(
        modes,
        json!([
            "image", "audio", "video", "raw", "hex", "markdown", "html", "run", "follow", "insight"
        ])
    );
}

#[test]
fn the_kept_mode_for_directories_measures_only_a_directory_of_the_listing() {
    let Some(shown) = node_value(
        "commander.js",
        "[['treemap','dir'], ['treemap','up'], ['treemap','other'], ['info','dir'], ['info','up'], \
          ['age','dir'], ['calendar','dir'], ['calendar','up'], ['hex','dir']]\
         .map(([kept, kind]) => m.dirModeToShow(kept, kind))",
    ) else {
        return;
    };
    assert_eq!(
        shown,
        json!(["treemap", "info", "info", "info", "info", "age", "calendar", "info", "info"])
    );

    // What the browser kept is used when it is a mode that is kept, and nothing else is.
    let read = node_value(
        "commander.js",
        "[m.keptMode('hex', ['info','raw','hex','preview'], 'preview'), \
          m.keptMode('run', ['info','raw','hex','preview'], 'preview'), \
          m.keptMode(null, ['info','raw','hex','preview'], 'preview'), \
          m.keptMode('treemap', ['info','treemap'], 'info'), \
          m.keptMode('', ['info','treemap'], 'info')]",
    )
    .unwrap();
    assert_eq!(
        read,
        json!(["hex", "preview", "preview", "treemap", "info"])
    );
}

#[test]
fn the_size_of_a_file_is_told_short_and_from_a_thousand_bytes_on_also_exactly() {
    let Some(sizes) = node_value(
        "commander.js",
        "[0, 181, 999, 1000, 245512, 56076944, 1234567890123].map(m.sizeInWords)",
    ) else {
        return;
    };
    assert_eq!(
        sizes,
        json!([
            "0 B",
            "181 B",
            "999 B",
            "1.0 kB (1 000 bytes)",
            "245.5 kB (245 512 bytes)",
            "56.1 MB (56 076 944 bytes)",
            "1.2 TB (1 234 567 890 123 bytes)"
        ])
    );
}

#[test]
fn a_file_that_may_not_be_read_says_which_permission_letters_stand_in_the_way() {
    let file = |mode: &str, acl: &str| {
        format!(
            "{{mode:{mode},owner:{{id:0,name:'root'}},group:{{id:10,name:'wheel'}},access_control:{acl}}}"
        )
    };
    let why = |file: String, runs_as: &str| {
        node_value(
            "commander.js",
            &format!("m.whyNotReadable({file}, {runs_as})"),
        )
    };
    let you = "{user:{id:501,name:'you'},groups:[20,12]}";

    // Neither the owner nor in the group: the last three letters count.
    let Some(as_another) = why(file("0o640", "[]"), you) else {
        return;
    };
    assert_eq!(
        as_another,
        json!([
            "The Commander runs as you (501): neither the owner, root (0), nor a member of the group wheel (10).",
            "The permissions are rw- r-- --- (640), and everyone else may not read: the last three letters, ---, have no r."
        ])
    );

    // In the group: the middle three count.
    let in_the_group = why(
        file("0o604", "[]"),
        "{user:{id:501,name:'you'},groups:[20,10]}",
    )
    .unwrap();
    assert_eq!(
        in_the_group,
        json!([
            "The Commander runs as you (501): not the owner, root (0), but a member of the group wheel (10).",
            "The permissions are rw- --- r-- (604), and the group may not read: the middle three letters, ---, have no r."
        ])
    );

    // The owner: the first three count, also when the group and everyone else may read.
    let owned = why(
        "{mode:0o244,owner:{id:501,name:'you'},group:{id:20,name:'staff'},access_control:[]}"
            .to_string(),
        you,
    )
    .unwrap();
    assert_eq!(
        owned,
        json!([
            "The Commander runs as you (501): the owner of the file.",
            "The permissions are -w- r-- r-- (244), and the owner may not read: the first three letters, -w-, have no r."
        ])
    );

    // The letters allow it: an entry of the access control list that denies is named,
    // and without one the sentence says that it is not the letters.
    let by_the_list = why(
        file(
            "0o644",
            "['group:everyone deny read', 'user:you allow write']",
        ),
        you,
    )
    .unwrap();
    assert_eq!(
        by_the_list[1],
        json!("The permissions, rw- r-- r-- (644), let everyone else read, so something else refuses: the access control list of the file has group:everyone deny read.")
    );
    let by_something_else = why(file("0o644", "null"), you).unwrap();
    assert_eq!(
        by_something_else[1],
        json!("The permissions, rw- r-- r-- (644), let everyone else read, so something else refuses: a protection the system keeps for this place, or the permissions of a directory above the file.")
    );

    // Root is not held back by the letters.
    let as_root = why(file("0o000", "[]"), "{user:{id:0,name:'root'},groups:[0]}").unwrap();
    assert_eq!(
        as_root,
        json!([
            "The Commander runs as root (0): the owner of the file.",
            "The permissions, --- --- --- (000), do not hold root back, so something else refuses: a protection the system keeps for this place, or the permissions of a directory above the file."
        ])
    );
}

#[test]
fn the_info_of_a_symlink_says_where_its_target_is() {
    let Some(facts) = node_value(
        "commander.js",
        "[{kind:'file',link:null}, \
          {kind:'dir',link:'../../shared/notes',link_path:'/Users/you/shared/notes',broken:false}, \
          {kind:'file',link:'/Users/you/a.txt',link_path:'/Users/you/a.txt',broken:false}, \
          {kind:'file',link:'/Users/you/alias/a.txt',link_path:'/Users/you/real/a.txt',broken:false}, \
          {kind:'other',link:'../gone.txt',link_path:'/Users/you/gone.txt',broken:true}, \
          {kind:'dir',link:'docs'}].map(m.linkFacts)",
    ) else {
        return;
    };
    assert_eq!(
        facts,
        json!([
            [],
            [
                ["Links to", "../../shared/notes"],
                ["Target path", "/Users/you/shared/notes"]
            ],
            // The link has the very path written: it is not said twice.
            [["Links to", "/Users/you/a.txt"]],
            // An absolute path that goes through another link is not where the target is.
            [
                ["Links to", "/Users/you/alias/a.txt"],
                ["Target path", "/Users/you/real/a.txt"]
            ],
            [
                ["Links to", "../gone.txt"],
                ["Target path", "/Users/you/gone.txt (nothing is there)"]
            ],
            // A listing that does not say where the target is.
            [["Links to", "docs"]]
        ])
    );

    // The raw view of a symlink that points at nothing says where the target would be.
    let why = node_value(
        "commander.js",
        "m.whyNoContent({kind:'other',link:'../gone.txt',link_path:'/Users/you/gone.txt',broken:true}).lines",
    )
    .unwrap();
    assert_eq!(
        why,
        json!([
            "The symlink points at ../gone.txt, and nothing is there.",
            "Its target would be at /Users/you/gone.txt."
        ])
    );
}

#[test]
fn an_item_that_is_no_file_says_why_it_has_no_content_to_show() {
    let Some(why) = node_value(
        "commander.js",
        "[{kind:'other',special:'pipe',link:null,broken:false}, \
          {kind:'other',special:'character_device',link:'/dev/null',broken:false}, \
          {kind:'other',link:null,broken:false}, \
          {kind:'other',link:'gone.txt',broken:true}].map(m.whyNoContent)",
    ) else {
        return;
    };
    let cannot = "The content of this item cannot be shown.";
    let files_only = "The Commander reads the content of files only.";
    assert_eq!(
        why,
        json!([
            {"heading": cannot, "lines": [
                "It is a pipe: what one program writes into it, another program reads out of it, and nothing of it is kept on a disk.",
                "Reading it waits until a program writes, and takes what was written away from the program it was meant for.",
                files_only
            ]},
            {"heading": cannot, "lines": [
                "The symlink points at /dev/null, which is a character device: a name for a device or a service of the system, such as a terminal or /dev/null, and not a file with content on a disk.",
                "Reading it asks the device for bytes. That may never end, may wait for input that never comes, or may take input away from the program it was meant for.",
                files_only
            ]},
            {"heading": cannot, "lines": [
                "It is neither a file nor a directory, and the Commander cannot tell what it is.",
                files_only
            ]},
            {"heading": "There is no content to show.", "lines": [
                "The symlink points at gone.txt, and nothing is there."
            ]}
        ])
    );
}

#[test]
fn the_permission_letters_come_in_three_groups() {
    let Some(letters) = node_value(
        "commander.js",
        "[0o755, 0o640, 0o1777, 0o4644].map(m.permissionLetters)",
    ) else {
        return;
    };
    assert_eq!(
        letters,
        json!([
            ["rwx", "r-x", "r-x"],
            ["rw-", "r--", "---"],
            ["rwx", "rwx", "rwt"],
            ["rwS", "r--", "r--"]
        ])
    );
}

#[test]
fn permissions_are_written_as_letters_with_the_number_beside() {
    let Some(written) = node_value(
        "commander.js",
        "[0o755, 0o644, 0o600, 0, 0o777, 0o1777, 0o4755, 0o2750, 0o4644, 0o1776, 0o7].map(m.permissionsInWords)",
    ) else {
        return;
    };
    assert_eq!(
        written,
        json!([
            "rwx r-x r-x (755)",
            "rw- r-- r-- (644)",
            "rw- --- --- (600)",
            "--- --- --- (000)",
            "rwx rwx rwx (777)",
            // The sticky bit, set-user-id and set-group-id stand where the x would be.
            "rwx rwx rwt (1777)",
            "rws r-x r-x (4755)",
            "rwx r-s --- (2750)",
            // A capital letter: the bit is set and the x under it is not.
            "rwS r-- r-- (4644)",
            "rwx rwx rwT (1776)",
            "--- --- rwx (007)"
        ])
    );
}

#[test]
fn the_inspector_tells_who_holds_an_item_and_for_a_symlink_also_its_target() {
    let Some(holders) = node_value(
        "commander.js",
        "[{id:501,name:'you'}, {id:20,name:null}, {id:0,name:'root'}].map(m.holderInWords)",
    ) else {
        return;
    };
    assert_eq!(holders, json!(["you (501)", "20", "root (0)"]));

    let own = "{mode:0o755,owner:{id:501,name:'you'},group:{id:20,name:'staff'}}";
    let of_target = "{mode:0o644,owner:{id:0,name:'root'},group:{id:0,name:null}}";
    // An item that is no link: three lines.
    let plain = node_value(
        "commander.js",
        &format!("m.permissionFacts({{link:null}}, {{item:{own},target:null}})"),
    )
    .unwrap();
    assert_eq!(
        plain,
        json!([
            ["Permissions", "rwx r-x r-x (755)", "permissions"],
            ["Owner", "you (501)"],
            ["Group", "staff (20)"]
        ])
    );
    // A symlink: its own three, then those of what it points at.
    let link = node_value(
        "commander.js",
        &format!("m.permissionFacts({{link:'docs'}}, {{item:{own},target:{of_target}}})"),
    )
    .unwrap();
    assert_eq!(
        link,
        json!([
            ["Symlink permissions", "rwx r-x r-x (755)", "permissions"],
            ["Symlink owner", "you (501)"],
            ["Symlink group", "staff (20)"],
            ["Target permissions", "rw- r-- r-- (644)", "permissions"],
            ["Target owner", "root (0)"],
            ["Target group", "0"]
        ])
    );
    // What the system keeps beside the bits: a list with nothing in it says so, entries
    // and attributes are one to a line, and a list the system did not give is left out.
    let beside = node_value(
        "commander.js",
        &format!(
            "m.permissionFacts({{link:null}}, {{item:Object.assign({own}, {{flags:['hidden','restricted'],\
             access_control:[],extended_attributes:[{{name:'com.example.note',size:5,kind:'unexpected'}},\
             {{name:'com.example.other',size:null,kind:'ordinary'}}]}}),target:null}}).slice(3)"
        ),
    )
    .unwrap();
    assert_eq!(
        beside,
        json!([
            // A list with something in it says that it is drawn as a list; "none" is words.
            ["Flags", "hidden, restricted", "list"],
            ["ACL", "none"],
            ["XAttr", "com.example.note (5 B)\ncom.example.other", "list"]
        ])
    );
    // A label that is written short is written out for the pointer that rests on it.
    let in_full = node_value(
        "commander.js",
        "['XAttr','ACL','Symlink XAttr','Target ACL','Flags','Symlink permissions','Kind'].map(m.labelInFull)",
    )
    .unwrap();
    assert_eq!(
        in_full,
        json!([
            "Extended attributes",
            "Access control list",
            "Symlink extended attributes",
            "Target access control list",
            null,
            null,
            null
        ])
    );
    let of_link = node_value(
        "commander.js",
        &format!(
            "m.permissionFacts({{link:'docs'}}, {{item:Object.assign({own}, {{flags:[],access_control:null}}),\
             target:Object.assign({of_target}, {{access_control:['group:everyone deny delete']}})}})\
             .map(line => line[0])"
        ),
    )
    .unwrap();
    assert_eq!(
        of_link,
        json!([
            "Symlink permissions",
            "Symlink owner",
            "Symlink group",
            "Symlink flags",
            "Target permissions",
            "Target owner",
            "Target group",
            "Target ACL"
        ])
    );

    // A symlink that points at nothing has only its own.
    let broken = node_value(
        "commander.js",
        &format!(
            "m.permissionFacts({{link:'missing',broken:true}}, {{item:{own},target:null}}).length"
        ),
    )
    .unwrap();
    assert_eq!(broken, json!(3));
}

#[test]
fn data_that_an_item_carries_out_of_sight_is_warned_about() {
    let holding = |attributes: &str| {
        format!(
            "{{mode:0o644,owner:{{id:501,name:'you'}},group:{{id:20,name:'staff'}},\
             extended_attributes:{attributes}}}"
        )
    };
    let warning = |row: &str, item: &str, target: &str| {
        node_value(
            "commander.js",
            &format!("m.hiddenDataWarning({row}, {{item:{item},target:{target}}})"),
        )
    };
    let ordinary = holding("[{name:'com.apple.quarantine',size:57,kind:'ordinary'}]");
    let hiding = holding(
        "[{name:'com.apple.quarantine',size:57,kind:'ordinary'},\
          {name:'com.apple.ResourceFork',size:20000,kind:'resource_fork'},\
          {name:'payload',size:null,kind:'unexpected'}]",
    );
    let file = "{kind:'file',link:null}";
    let Some(of_ordinary) = warning(file, &ordinary, "null") else {
        return;
    };
    // Usual notes, no attributes, and attributes that could not be read: no warning.
    assert_eq!(of_ordinary, Value::Null);
    for none in ["[]", "null"] {
        assert_eq!(
            warning(file, &holding(none), "null").unwrap(),
            Value::Null,
            "{none}"
        );
    }

    let of_file = warning(file, &hiding, "null").unwrap();
    assert!(of_file["heading"]
        .as_str()
        .unwrap()
        .starts_with("Suspicious: this file "));
    assert_eq!(
        of_file["found"],
        json!([
            {"name": "Resource fork", "size": "20.0 kB (20 000 bytes)"},
            {"name": "payload", "size": "size not known"}
        ])
    );
    let of_directory = warning("{kind:'dir',link:null}", &hiding, "null").unwrap();
    assert!(of_directory["heading"]
        .as_str()
        .unwrap()
        .contains("directory"));

    // A symlink is warned about for what it points at, and says that it is there.
    let of_link = warning("{kind:'file',link:'docs'}", &ordinary, &hiding).unwrap();
    assert_eq!(of_link["found"][0]["name"], json!("Target: Resource fork"));
}

/// The two rows of Open's page for `openers` (a JavaScript value) and `failure`, as
/// `[id, available, detail, why]`.
fn open_rows(openers: &str, failure: &str) -> Option<Value> {
    node_value(
        "commander.js",
        &format!(
            "m.openRows({openers}, {failure}).map(row => [row.id, row.available, row.detail, row.why])"
        ),
    )
}

#[test]
fn opens_page_names_the_app_and_says_how_many_there_are_to_choose_among() {
    let editor = "{id:'/Applications/Editor.app',name:'Editor'}";
    let viewer = "{id:'/Applications/Viewer.app',name:'Viewer'}";
    let Some(rows) = open_rows(
        &format!("{{default_app:{editor},apps:[{editor},{viewer}],system_chooser:false}}"),
        "null",
    ) else {
        return;
    };
    assert_eq!(
        rows,
        json!([
            ["default", true, "Editor", null],
            ["with", true, "choose among 2 apps", null]
        ])
    );

    // An item that no app is set for can still be opened with one that is chosen.
    assert_eq!(
        open_rows(
            &format!("{{default_app:null,apps:[{viewer}],system_chooser:false}}"),
            "null"
        ),
        Some(json!([
            [
                "default",
                false,
                "with the app the system has for it",
                "No app is set to open it."
            ],
            ["with", true, "choose among 1 app", null]
        ]))
    );

    // One that there is no app for at all cannot be opened.
    let none = open_rows("{default_app:null,apps:[],system_chooser:false}", "null").unwrap();
    assert_eq!(none[0][1], json!(false));
    assert_eq!(none[1][1], json!(false));
    assert_eq!(none[1][3], json!("No app is offered for it."));
}

#[test]
fn opens_page_waits_for_the_apps_and_still_opens_when_they_cannot_be_asked_for() {
    // While the apps are asked for, neither row can be chosen.
    let Some(asking) = open_rows("null", "null") else {
        return;
    };
    assert_eq!(asking[0][1], json!(false));
    assert_eq!(asking[1][1], json!(false));
    assert_eq!(asking[0][3], asking[1][3]);
    let why = asking[0][3].as_str().expect("a reason");
    assert!(why.starts_with("Asking which apps there are"), "{why}");

    // When the asking failed, the item is still opened with the app the system has for it,
    // unnamed, and the second row says what went wrong.
    assert_eq!(
        open_rows("null", "'there is no desktop'"),
        Some(json!([
            ["default", true, "with the app the system has for it", null],
            ["with", false, "choose among 0 apps", "there is no desktop"]
        ]))
    );

    // Where the system has its own window to choose an app in, it names no apps: both rows
    // are there, and the second one opens that window.
    assert_eq!(
        open_rows("{default_app:null,apps:[],system_chooser:true}", "null"),
        Some(json!([
            ["default", true, "with the app the system has for it", null],
            ["with", true, "the system asks which app", null]
        ]))
    );
}

#[test]
fn a_search_offers_two_places_and_two_readings_and_a_key_goes_round_them() {
    let Some(value) = node_value(
        "commander.js",
        "[m.SEARCH_PLACES.map(place => place.id), m.SEARCH_READINGS.map(reading => reading.id), \
         m.choiceAfter(m.SEARCH_PLACES, 'content'), m.choiceAfter(m.SEARCH_PLACES, 'names'), \
         m.choiceAfter(m.SEARCH_READINGS, 'exact'), m.choiceAfter(m.SEARCH_READINGS, 'regex')]",
    ) else {
        return;
    };
    // The first of each is what a search starts with; the ids are what the Commander is
    // asked with.
    assert_eq!(
        value,
        json!([
            ["content", "names"],
            ["exact", "regex"],
            "names",
            "content",
            "regex",
            "exact"
        ])
    );
}

#[test]
fn a_find_is_shown_by_its_path_from_the_searched_directory_on() {
    let Some(value) = node_value(
        "commander.js",
        "[m.pathBelow('/Users/you/work', '/Users/you/work/docs/notes.md'), \
         m.pathBelow('/', '/etc/hosts'), \
         m.pathBelow('/Users/you/work', '/Users/you/workshop/a.txt'), \
         m.pathBelow('/Users/you/work', '/Users/you/work')]",
    ) else {
        return;
    };
    // A path that is not below the directory is shown whole; a name that only begins as
    // the directory's does is not below it.
    assert_eq!(
        value,
        json!([
            "docs/notes.md",
            "etc/hosts",
            "/Users/you/workshop/a.txt",
            "/Users/you/work"
        ])
    );
}

#[test]
fn a_search_says_how_far_it_is_and_what_it_found() {
    let Some(value) = node_value(
        "commander.js",
        "[m.searchingInWords('content', 1240, 3), m.searchingInWords('names', 1, 0), \
         m.searchInWords('content', {engine:'ripgrep',searched:240,unread:0,hits:3,cut_short:false}, 2), \
         m.searchInWords('content', {engine:'grep',searched:1,unread:1,hits:1,cut_short:false}, 1), \
         m.searchInWords('names', {engine:'ripgrep',searched:5200,unread:2,hits:4,cut_short:false}, 0), \
         m.searchInWords('names', {engine:'grep',searched:12,unread:0,hits:0,cut_short:false}, 0), \
         m.searchInWords('content', {engine:'ripgrep',searched:90,unread:0,hits:1000,cut_short:true}, 31)]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            "Searching \u{2026} 1,240 files read, 3 found",
            "Searching \u{2026} 1 name looked at, 0 found",
            "Found on 3 lines of 2 files. Read 240 files of text with ripgrep.",
            "Found on 1 line of 1 file. Read 1 file of text with grep. 1 directory was not read.",
            "Found in 4 names. Looked at 5,200 names with ripgrep. 2 directories were not read.",
            "Not found. Looked at 12 names with grep.",
            "These are the first 1,000 finds; there are more. Read 90 files of text with ripgrep."
        ])
    );
}

#[test]
fn an_answer_that_ends_in_a_find_has_no_result() {
    let Some(value) = node_value(
        "commander.js",
        "[m.resultOf('{\"type\":\"hit\",\"path\":\"/a/b\",\"kind\":\"file\"}\\n').kind, \
         m.resultOf('{\"type\":\"hit\",\"path\":\"/a/b\",\"kind\":\"file\"}\\n\
{\"type\":\"searched\",\"engine\":\"grep\",\"searched\":1,\"unread\":0,\"hits\":1,\"cut_short\":false}\\n').type]",
    ) else {
        return;
    };
    // A search whose worker ended after a find and before its last line was cut off.
    assert_eq!(value, json!(["other", "searched"]));
}

#[test]
fn choosing_follow_keeps_no_mode_for_the_files_after_it() {
    let Some(kept) = node_value(
        "commander.js",
        "[['follow','raw'], ['follow','hex'], ['follow','markdown']]\
         .map(([mode, usual]) => m.fileModeToKeep(mode, usual))",
    ) else {
        return;
    };
    assert_eq!(kept, json!([null, null, null]));
}

#[test]
fn a_follow_view_lets_go_of_its_oldest_pieces_and_keeps_enough_lines() {
    let Some(value) = node_value(
        "commander.js",
        "[m.FOLLOW_KEEPS, \
          m.piecesToLetGo([], 10), \
          m.piecesToLetGo([4, 3, 2], 10), \
          m.piecesToLetGo([4, 3, 3], 10), \
          m.piecesToLetGo([4, 3, 3, 1], 10), \
          m.piecesToLetGo([4, 3, 3, 4], 10), \
          m.piecesToLetGo([4, 3, 3, 7], 10), \
          m.piecesToLetGo([1, 1, 50], 10), \
          m.piecesToLetGo([50], 10), \
          m.piecesToLetGo([2, 0, 0, 30, 0], 10)]",
    ) else {
        return;
    };
    // Pieces go from the start while those left still hold the lines that are kept; the
    // newest piece stays, however many lines it holds or however few.
    assert_eq!(value, json!([5000, 0, 0, 0, 0, 1, 2, 2, 0, 3]));
}

#[test]
fn a_follow_view_says_what_happened_to_the_file_and_where_it_stands() {
    let Some(value) = node_value(
        "commander.js",
        "[m.followChangeInWords('emptied', 'app.log'), \
          m.followChangeInWords('replaced', 'app.log'), \
          m.followChangeInWords('gone', 'app.log'), \
          m.followChangeInWords('back', 'app.log'), \
          m.followChangeInWords('grown', 'app.log'), \
          m.followSkippedInWords(201400), \
          m.followFoot('app.log', { size: 267000, atEnd: true, below: 0, silent: 0 }), \
          m.followFoot('app.log', { size: 267000, atEnd: false, below: 0, silent: 0 }), \
          m.followFoot('app.log', { size: 267000, atEnd: false, below: 1, silent: 0 }), \
          m.followFoot('app.log', { size: 267000, atEnd: false, below: 12, silent: 0 }), \
          m.followFoot('app.log', { size: 267000, atEnd: true, below: 0, silent: 3 })]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            "app.log was emptied; this is what it holds now",
            "another file is called app.log now; this is the new one",
            "app.log is gone; what is still written to it is shown",
            "app.log is back",
            "",
            "the 201.4 kB before this are not shown; raw shows the file from its start",
            "267.0 kB \u{2014} following",
            "267.0 kB \u{2014} following; End goes to the newest line",
            "267.0 kB \u{2014} following; 1 new line below, End shows them",
            "267.0 kB \u{2014} following; 12 new lines below, End shows them",
            "app.log has not answered for 3 s"
        ])
    );
}

#[test]
fn an_answer_that_ends_in_a_step_of_a_following_has_no_result() {
    let Some(value) = node_value(
        "commander.js",
        "[m.resultOf('{\"type\":\"followed\",\"offset\":0,\"size\":0,\"data\":\"\"}\\n').kind, \
         m.resultOf('{\"type\":\"followed\",\"offset\":0,\"size\":0,\"data\":\"\"}\\n\
{\"type\":\"error\",\"kind\":\"not_a_regular_file\",\"error\":\"not a regular file: /a\"}\\n').kind]",
    ) else {
        return;
    };
    // A following never has a result: it ends in an error, or it was cut off.
    assert_eq!(value, json!(["other", "not_a_regular_file"]));
}

#[test]
fn an_edit_view_keeps_the_line_endings_of_its_file() {
    let Some(value) = node_value(
        "commander.js",
        "[m.lineEndingOf(''), \
          m.lineEndingOf('one line'), \
          m.lineEndingOf('one\\ntwo\\n'), \
          m.lineEndingOf('one\\r\\ntwo\\r\\n'), \
          m.lineEndingOf('one\\r\\ntwo'), \
          m.lineEndingOf('one\\r\\ntwo\\n'), \
          m.lineEndingOf('one\\rtwo\\r'), \
          m.textForEditing('one\\r\\ntwo\\rthree\\nfour'), \
          m.textToSave('one\\ntwo\\n', 'crlf'), \
          m.textToSave('one\\ntwo\\n', 'lf'), \
          m.textToSave('one\\ntwo\\n', 'mixed'), \
          m.textToSave(m.textForEditing('a\\r\\n\\r\\nb\\r\\n'), 'crlf')]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            "lf",
            "lf",
            "lf",
            "crlf",
            "crlf",
            "mixed",
            "mixed",
            "one\ntwo\nthree\nfour",
            "one\r\ntwo\r\n",
            "one\ntwo\n",
            "one\ntwo\n",
            "a\r\n\r\nb\r\n"
        ])
    );
}

#[test]
fn an_edit_view_knows_the_key_that_saves() {
    let Some(value) = node_value(
        "commander.js",
        "[m.isSaveKey({ key: 's', metaKey: true }), \
          m.isSaveKey({ key: 'S', ctrlKey: true }), \
          m.isSaveKey({ key: 's' }), \
          m.isSaveKey({ key: 's', metaKey: true, shiftKey: true }), \
          m.isSaveKey({ key: 's', ctrlKey: true, altKey: true }), \
          m.isSaveKey({ key: 'a', metaKey: true }), \
          m.saveKeyName('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)'), \
          m.saveKeyName('Mozilla/5.0 (X11; Linux x86_64)')]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            true,
            true,
            false,
            false,
            false,
            false,
            "\u{2318}S",
            "Ctrl+S"
        ])
    );
}

#[test]
fn an_edit_view_says_where_its_text_stands() {
    let Some(value) = node_value(
        "commander.js",
        "[m.editFoot({ size: 62, ending: 'lf', changed: false, saving: false, saved: null, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 62, ending: 'crlf', changed: false, saving: false, saved: null, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 62, ending: 'mixed', changed: false, saving: false, saved: null, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 62, ending: 'lf', changed: true, saving: false, saved: null, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 62, ending: 'lf', changed: true, saving: true, saved: null, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 88, ending: 'lf', changed: false, saving: false, saved: { at: '23:59:07', written: 'swapped_in' }, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 88, ending: 'lf', changed: false, saving: false, saved: { at: '23:59:07', written: 'in_place' }, saveKey: 'Ctrl+S' }), \
          m.editFoot({ size: 88, ending: 'lf', changed: true, saving: false, saved: { at: '23:59:07', written: 'in_place' }, saveKey: 'Ctrl+S' }), \
          m.unsavedInWords('Ctrl+S', true), \
          m.withNameForPath('/a/b.txt is not saved: it is not there any more', '/a/b.txt', 'b.txt'), \
          m.timeOfDay(new Date(1999, 11, 31, 23, 59, 7)), \
          m.timeOfDay(new Date(1999, 11, 31, 0, 5, 0)), \
          m.fileModeToKeep('edit', 'raw')]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            "62 B \u{2014} Ctrl+S saves, Esc leaves",
            "62 B \u{2014} Ctrl+S saves, Esc leaves; its CRLF line endings are kept",
            "62 B \u{2014} Ctrl+S saves, Esc leaves; its line endings are mixed, and a save makes them all LF",
            "Changed \u{2014} Ctrl+S saves, Esc leaves",
            "Saving \u{2026}",
            "Saved 23:59:07 \u{2014} 88 B, written as a new file in its place",
            "Saved 23:59:07 \u{2014} 88 B, written into the file itself",
            "Changed \u{2014} Ctrl+S saves, Esc leaves",
            "Not saved. Ctrl+S saves; Esc twice in the text discards the changes.",
            "b.txt is not saved: it is not there any more",
            "23:59:07",
            "00:05:00",
            null
        ])
    );
}

#[test]
fn an_edit_view_finds_the_place_that_raw_was_scrolled_to() {
    let Some(value) = node_value(
        "commander.js",
        "[m.offsetForEditing('one\\ntwo\\nthree', 4), \
          m.offsetForEditing('one\\r\\ntwo\\r\\nthree', 5), \
          m.offsetForEditing('one\\r\\ntwo\\r\\nthree', 10), \
          m.offsetForEditing('\\uFEFFone\\ntwo', 4), \
          m.offsetForEditing('one\\ntwo', 0), \
          m.offsetForEditing('one\\ntwo', 99), \
          m.offsetForEditing('', 3)]",
    ) else {
        return;
    };
    // A line break of two characters is one in the field, and a byte order mark, which raw
    // does not show, is a character of the field; a place past the end is the end.
    assert_eq!(value, json!([4, 4, 8, 5, 0, 7, 0]));
}

#[test]
fn a_hex_edit_finds_the_bytes_in_the_rows_of_the_hex_view() {
    let Some(value) = node_value(
        "commander.js",
        "(() => { \
           const bytes = Uint8Array.from({ length: 32 }, (unused, index) => 0x41 + index); \
           const rows = m.hexRows(bytes, 0); \
           const row = rows.split('\\n')[1]; \
           return [ \
             rows.indexOf('\\n') + 1 === m.HEX_ROW_LENGTH, \
             [0, 7, 8, 15].map(index => row.substr(m.hexColumnOf(index), 2)), \
             [0, 7, 8, 15].map(index => row[m.textColumnOf(index)]), \
             [0, 9, 10, 11, 12, 13, 34, 35, 36, 59, 60, 75, 76].map(m.byteAtHexColumn), \
             [0x1f, 0x20, 0x41, 0x7e, 0x7f, 0xff].map(m.byteAsCharacter)]; \
         })()",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            true,
            ["51", "58", "59", "60"],
            ["Q", "X", "Y", "`"],
            [
                null,
                null,
                { "index": 0, "side": "hex", "nibble": 0 },
                { "index": 0, "side": "hex", "nibble": 1 },
                { "index": 0, "side": "hex", "nibble": 1 },
                { "index": 1, "side": "hex", "nibble": 0 },
                null,
                { "index": 8, "side": "hex", "nibble": 0 },
                { "index": 8, "side": "hex", "nibble": 1 },
                null,
                { "index": 0, "side": "text", "nibble": 0 },
                { "index": 15, "side": "text", "nibble": 0 },
                null
            ],
            [".", " ", "A", "~", ".", "."]
        ])
    );
}

#[test]
fn a_hex_edit_writes_digits_and_sends_its_changes_in_runs() {
    let Some(value) = node_value(
        "commander.js",
        "[m.withNibble(0x12, 0xa, 0), \
          m.withNibble(0x12, 0xa, 1), \
          m.withNibble(0xff, 0, 0), \
          m.runsOfBytes(new Map()), \
          m.runsOfBytes(new Map([[9, 3], [5, 1], [6, 2], [7, 0], [300, 255]])), \
          m.sameVersion({ size: 1, modified_seconds: 2, modified_nanoseconds: 3 }, { size: 1, modified_seconds: 2, modified_nanoseconds: 3 }), \
          m.sameVersion({ size: 1, modified_seconds: 2, modified_nanoseconds: 3 }, { size: 1, modified_seconds: 2, modified_nanoseconds: 4 }), \
          m.sameVersion(null, { size: 1, modified_seconds: 2, modified_nanoseconds: 3 })]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            0xa2,
            0x1a,
            0x0f,
            [],
            [
                { "offset": 5, "bytes": [1, 2, 0] },
                { "offset": 9, "bytes": [3] },
                { "offset": 300, "bytes": [255] }
            ],
            true,
            false,
            false
        ])
    );
}

#[test]
fn a_hex_edit_says_where_its_cursor_and_its_changes_stand() {
    let Some(value) = node_value(
        "commander.js",
        "[m.hexEditFoot({ offset: 0xaa471, value: 0xde, changed: 0, saving: false, saved: null, saveKey: 'Ctrl+S' }), \
          m.hexEditFoot({ offset: 0, value: 5, changed: 1, saving: false, saved: null, saveKey: 'Ctrl+S' }), \
          m.hexEditFoot({ offset: 0, value: 5, changed: 3, saving: false, saved: { at: '23:59:07' }, saveKey: 'Ctrl+S' }), \
          m.hexEditFoot({ offset: 0, value: 5, changed: 0, saving: false, saved: { at: '23:59:07' }, saveKey: 'Ctrl+S' }), \
          m.hexEditFoot({ offset: 0, value: 5, changed: 3, saving: true, saved: null, saveKey: 'Ctrl+S' }), \
          m.unsavedInWords('Ctrl+S', false)]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            "At 000aa471: de (222) \u{2014} type over the bytes; Tab goes between the digits and the text, Esc leaves",
            "At 00000000: 05 (5) \u{2014} 1 byte changed, Ctrl+S saves, Esc leaves",
            "At 00000000: 05 (5) \u{2014} 3 bytes changed, Ctrl+S saves, Esc leaves",
            "At 00000000: 05 (5) \u{2014} saved 23:59:07",
            "Saving \u{2026}",
            "Not saved. Ctrl+S saves; Esc twice discards the changes."
        ])
    );
}

#[test]
fn the_keys_to_the_top_and_the_bottom_are_told_from_the_browsers() {
    let Some(value) = node_value(
        "commander.js",
        "[{ key: 'ArrowUp', metaKey: true }, \
          { key: 'ArrowDown', metaKey: true }, \
          { key: 'ArrowDown', metaKey: true, shiftKey: true }, \
          { key: 'Home', ctrlKey: true }, \
          { key: 'End', ctrlKey: true }, \
          { key: 'ArrowUp' }, \
          { key: 'Home' }, \
          { key: 'ArrowUp', ctrlKey: true }, \
          { key: 'ArrowDown', ctrlKey: true, shiftKey: true }, \
          { key: 'Home', metaKey: true }, \
          { key: 'ArrowUp', metaKey: true, altKey: true }, \
          { key: 'ArrowUp', metaKey: true, ctrlKey: true }, \
          { key: 'ArrowLeft', metaKey: true }].map(m.endOfKey)",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            "top", "bottom", "bottom", "top", "bottom", null, null, "top", "bottom", null, null,
            null, null
        ])
    );
}

#[test]
fn the_help_sheet_explains_the_keys_in_its_tabs() {
    let Some(value) = node_value(
        "commander.js",
        "(() => { \
           const keysOf = tab => tab.sections.flatMap(section => section.rows).flatMap(row => row.keys); \
           const rows = m.KEY_HELP.flatMap(tab => tab.sections).flatMap(section => section.rows); \
           return [ \
             m.KEY_HELP.map(tab => tab.key + ' ' + tab.name), \
             keysOf(m.KEY_HELP[0]), \
             keysOf(m.KEY_HELP[1]).includes('Shift Space'), \
             ['Esc', 'Cmd \u{2191}', 'Cmd \u{2193}', 'Ctrl \u{2191}', 'Ctrl \u{2193}', 'Ctrl Home', 'Ctrl End', \
              'Option \u{2191}', 'Option \u{2193}', 'Alt \u{2191}', 'Alt \u{2193}', 'E', '?'] \
               .every(key => keysOf(m.KEY_HELP[2]).includes(key)), \
             rows.every(row => row.keys.length > 0 && row.does.endsWith('.')), \
             m.KEY_HELP.every(tab => tab.about.length > 0), \
             ['Cmd \u{2190}', 'Alt \u{2190}', 'Ctrl \u{2192}', 'Cmd Space', 'Ctrl Tab', 'Cmd T', 'Ctrl W', 'Cmd 1', 'Ctrl 1', 'Win', 'F12', 'PageUp', '[', '{'] \
               .every(key => keysOf(m.KEY_HELP[3]).includes(key))]; \
         })()",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            ["1 basic", "2 medium", "3 advanced", "4 unavailable"],
            [
                "Tab",
                "Shift Tab",
                "\u{2191}",
                "\u{2193}",
                "Enter",
                "Shift Backspace",
                "a \u{2026} z",
                "0 \u{2026} 9",
                ". _ -",
                "Space"
            ],
            true,
            true,
            true,
            true,
            true
        ])
    );
}

#[test]
fn a_key_of_the_help_sheet_chooses_a_tab() {
    let Some(value) = node_value(
        "commander.js",
        "[['1', 2], ['2', 0], ['3', 0], ['ArrowLeft', 2], ['ArrowLeft', 0], ['ArrowRight', 0], \
          ['ArrowRight', 2], ['ArrowRight', 3], ['4', 1], ['5', 1], ['a', 1], ['Enter', 1], [' ', 1]] \
           .map(([key, shown]) => m.helpTabOfKey(key, shown))",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([0, 1, 2, 1, 0, 1, 3, 3, 3, null, null, null, null])
    );
}

#[test]
fn the_keys_that_move_a_page_are_told_from_the_browsers() {
    let Some(value) = node_value(
        "commander.js",
        "[{ key: 'PageUp' }, \
          { key: 'PageDown', shiftKey: true }, \
          { key: 'ArrowUp', altKey: true }, \
          { key: 'ArrowDown', altKey: true }, \
          { key: 'ArrowDown', altKey: true, shiftKey: true }, \
          { key: 'ArrowUp' }, \
          { key: 'ArrowLeft', altKey: true }, \
          { key: 'ArrowUp', altKey: true, metaKey: true }, \
          { key: 'ArrowUp', altKey: true, ctrlKey: true }, \
          { key: 'PageUp', ctrlKey: true }, \
          { key: 'PageUp', altKey: true }].map(m.pageOfKey)",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!(["up", "down", "up", "down", "down", null, null, null, null, null, null])
    );
}

#[test]
fn download_is_for_files_and_upload_for_a_directory_that_may_be_written_to() {
    // [available, why, detail] of Download and of Upload.
    let last_two = |situation: &str| {
        node_value(
            "commander.js",
            &format!(
                "m.actionChoices({{destination:null,sameDirectory:false,onThisMachine:true,{situation}}})\
                 .slice(15, 17).map(choice => [choice.id, choice.available, choice.why, choice.detail])"
            ),
        )
    };
    let Some(one_file) = last_two("where:'files',count:1,files:1") else {
        return;
    };
    assert_eq!(
        one_file,
        json!([
            [
                "download",
                true,
                null,
                "the browser saves it in its download folder"
            ],
            [
                "upload",
                true,
                null,
                "files you choose, into this directory"
            ]
        ])
    );
    // Several items of which some are files: those are downloaded.
    let some_files = last_two("where:'files',count:5,files:3").unwrap();
    assert_eq!(
        some_files[0],
        json!([
            "download",
            true,
            null,
            "the browser saves them in its download folder"
        ])
    );
    // No file among them, and nothing at all.
    let no_files = last_two("where:'files',count:2,files:0").unwrap();
    assert_eq!(
        no_files[0][2],
        json!("Only files can be downloaded, and none of these is one.")
    );
    let nothing = last_two("where:'files',count:0,files:0").unwrap();
    assert_eq!(nothing[0][2], json!("Nothing is selected."));
    // Upload needs no item, and from the inspector it goes where the inspected item is.
    assert_eq!(nothing[1][1], json!(true));
    let from_inspector = last_two("where:'inspector',count:1,files:1,originLocked:true").unwrap();
    assert_eq!(
        from_inspector[1],
        json!([
            "upload",
            false,
            "The Commander may not write in the directory this item is in.",
            "files you choose, into the directory this item is in"
        ])
    );

    // Which rows are files a browser can download.
    let names = node_value(
        "commander.js",
        "m.downloadable([{name:'a.txt',kind:'file'},{name:'docs',kind:'dir'},\
           {name:'link.txt',kind:'file',link:'a.txt'},{name:'gone',kind:'file',link:'x',broken:true},\
           {name:'pipe',kind:'other'}]).map(row => row.name)",
    )
    .unwrap();
    assert_eq!(names, json!(["a.txt", "link.txt"]));
    let said = node_value(
        "commander.js",
        "[m.downloadedInWords(['a.txt'], 0), m.downloadedInWords(['a.txt', 'b.txt'], 1), \
          m.downloadedInWords(['a.txt'], 2)]",
    )
    .unwrap();
    assert_eq!(
        said,
        json!([
            "The browser saves a.txt in its download folder.",
            "The browser saves 2 files in its download folder. 1 item is no file, and was left out.",
            "The browser saves a.txt in its download folder. 2 items are no files, and were left out."
        ])
    );
}

#[test]
fn extract_is_for_one_archive_and_compress_for_what_is_selected() {
    // [id, available, why, detail] of Extract and of Compress.
    let last_two = |situation: &str| {
        node_value(
            "commander.js",
            &format!(
                "m.actionChoices({{destination:null,sameDirectory:false,onThisMachine:true,{situation}}})\
                 .slice(17, 19).map(choice => [choice.id, choice.available, choice.why, choice.detail])"
            ),
        )
    };
    let Some(one_archive) = last_two("where:'files',count:1,archive:true") else {
        return;
    };
    assert_eq!(
        one_archive,
        json!([
            ["extract", true, null, "unpacks the archive beside it"],
            [
                "compress",
                true,
                null,
                "packs into a zip, tgz, tar or gz file here"
            ]
        ])
    );
    // An item that is no archive, several items, and nothing at all.
    let no_archive = last_two("where:'files',count:1,archive:false").unwrap();
    assert_eq!(
        no_archive[0][2],
        json!("Extract unpacks a file whose name ends in .zip, .tgz, .tar.gz, .tar or .gz.")
    );
    assert_eq!(no_archive[1][1], json!(true));
    let several = last_two("where:'files',count:3,archive:false").unwrap();
    assert_eq!(
        several[0][2],
        json!("Extract unpacks one archive, and 3 are selected.")
    );
    assert_eq!(several[1][1], json!(true));
    let nothing = last_two("where:'files',count:0,archive:false").unwrap();
    assert_eq!(nothing[0][2], json!("Nothing is selected."));
    assert_eq!(nothing[1][2], json!("Nothing is selected."));
    // Both make an item in the directory, so that must take one.
    let locked = last_two("where:'inspector',count:1,archive:true,originLocked:true").unwrap();
    let why = "The Commander may not write in the directory this item is in.";
    assert_eq!(locked[0][2], json!(why));
    assert_eq!(locked[1][2], json!(why));

    // Which names say an archive, and which rows Extract unpacks.
    let archives = node_value(
        "commander.js",
        "['photos.zip', 'Photos.ZIP', 'src.tar.gz', 'src.tgz', 'src.tar', 'notes.txt.gz', \
          'notes.txt', '.zip', 'a.7z', 'photos.zip.partial'].map(m.archiveOf)",
    )
    .unwrap();
    assert_eq!(
        archives,
        json!([
            {"kind": "zip", "stem": "photos"},
            {"kind": "zip", "stem": "Photos"},
            {"kind": "tgz", "stem": "src"},
            {"kind": "tgz", "stem": "src"},
            {"kind": "tar", "stem": "src"},
            {"kind": "gz", "stem": "notes.txt"},
            null,
            null,
            null,
            null
        ])
    );
    let unpacked = node_value(
        "commander.js",
        "[{name:'a.zip',kind:'file'}, {name:'b.zip',kind:'dir'}, {name:'c.txt',kind:'file'}, \
          {name:'d.tgz',kind:'file',link:'x.tgz'}].filter(m.isArchive).map(row => row.name)",
    )
    .unwrap();
    assert_eq!(unpacked, json!(["a.zip", "d.tgz"]));
}

#[test]
fn the_names_offered_for_what_is_unpacked_and_for_an_archive_are_free() {
    let Some(unpacked_as) = node_value(
        "commander.js",
        "[m.extractName('photos.zip', []), m.extractName('photos.zip', ['photos']), \
          m.extractName('photos.zip', ['photos', 'photos 2.partial']), \
          m.extractName('my.photos.tar.gz', []), \
          m.extractName('notes.txt.gz', []), m.extractName('notes.txt.gz', ['notes.txt']), \
          m.extractName('README.gz', ['README'])]",
    ) else {
        return;
    };
    assert_eq!(
        unpacked_as,
        json!([
            "photos",
            "photos 2",
            "photos 3",
            "my.photos",
            "notes.txt",
            "notes 2.txt",
            "README 2"
        ])
    );
    let archives = node_value(
        "commander.js",
        "[m.archiveName(['notes.txt'], []), m.archiveName(['docs'], ['docs.zip']), \
          m.archiveName(['a', 'b'], []), m.archiveName(['a', 'b'], ['Archive.zip', 'Archive 2.zip.partial'])]",
    )
    .unwrap();
    assert_eq!(
        archives,
        json!([
            "notes.txt.zip",
            "docs 2.zip",
            "Archive.zip",
            "Archive 3.zip"
        ])
    );
    // Whether a typed name can be that of an archive: [ok, why].
    let checks = node_value(
        "commander.js",
        "(() => { const file = [{name:'a.txt',kind:'file'}], directory = [{name:'docs',kind:'dir'}], \
           two = [{name:'a.txt',kind:'file'}, {name:'b.txt',kind:'file'}], taken = ['old.zip']; \
           return [['all.zip', two], ['all.TGZ', two], ['all.tar.gz', directory], ['all.tar', two], \
             ['a.txt.gz', file], ['all.gz', two], ['docs.gz', directory], ['all.rar', two], ['all', two], \
             ['old.zip', two], ['a/b.zip', two], ['', two]] \
             .map(([typed, rows]) => { const check = m.archiveNameCheck(typed, rows, taken); return [check.ok, check.why]; }); })()",
    )
    .unwrap();
    let no_kind = "The name of an archive ends in .zip, .tgz, .tar.gz, .tar or .gz.";
    let one_file =
        "A .gz file holds one file. For several items or a directory, end the name in .zip, .tgz or .tar.";
    assert_eq!(
        checks,
        json!([
            [true, null],
            [true, null],
            [true, null],
            [true, null],
            [true, null],
            [false, one_file],
            [false, one_file],
            [false, no_kind],
            [false, no_kind],
            [false, "There is already an item called old.zip here."],
            [false, "A name cannot contain a slash."],
            [false, null]
        ])
    );
}

#[test]
fn an_unpacking_and_a_packing_say_how_far_they_are_and_how_they_ended() {
    let Some(running) = node_value(
        "commander.js",
        "[m.unpackingInWords({items:0,bytes:12000000}, {items:1,bytes:52400000}, 20), \
          m.unpackingInWords({items:0,bytes:0}, {items:1,bytes:52400000}, null), \
          m.unpackingInWords({items:3,bytes:0}, {items:6,bytes:0}, null), \
          m.unpackingInWords({items:9,bytes:0}, {items:1,bytes:0}, null), \
          m.packingInWords({items:0,bytes:12000000}, {items:6,bytes:52400000}, 20), \
          m.packingInWords({items:0,bytes:0}, {items:1,bytes:52400000}, null), \
          m.packingInWords({items:0,bytes:99000000}, {items:5301,bytes:52400000}, null), \
          m.packingInWords({items:0,bytes:0}, {items:3,bytes:0}, null)]",
    ) else {
        return;
    };
    assert_eq!(
        running,
        json!([
            "Unpacking \u{2026} 12.0 MB of 52.4 MB \u{b7} about 20 s left",
            "Unpacking \u{2026} 0 B of 52.4 MB",
            "Unpacking \u{2026} 3 of 6 items",
            "Unpacking \u{2026} 1 of 1 item",
            "Packing 6 items \u{2026} 12.0 MB of 52.4 MB \u{b7} about 20 s left",
            "Packing 1 item \u{2026} 0 B of 52.4 MB",
            "Packing 5,301 items \u{2026} 52.4 MB of 52.4 MB",
            "Packing 3 items \u{2026}"
        ])
    );
    let over = node_value(
        "commander.js",
        "[m.extractedInWords('photos.zip', 'photos', false, 52400000, 12000), \
          m.extractedInWords('notes.txt.gz', 'notes.txt', true, 41, 30), \
          m.extractedInWords('link.tgz', 'link', false, null, 2000), \
          m.compressedInWords(['a', 'b', 'c'], 'Archive.zip', 9000000, 400), \
          m.compressedInWords(['notes.txt'], 'notes.txt.zip', 180, 20)]",
    )
    .unwrap();
    assert_eq!(
        over,
        json!([
            "Unpacked photos.zip, 52.4 MB. It took 12 s, 4.4 MB per second. What was in it is in photos.",
            "Unpacked notes.txt.gz, 41 B. It took no time to speak of. The file in it is notes.txt.",
            "Unpacked link.tgz. It took 2.0 s. What was in it is in link.",
            "Packed 3 items into Archive.zip, 9.0 MB. It took 0.4 s, 22.5 MB per second.",
            "Packed notes.txt into notes.txt.zip, 180 B. It took no time to speak of."
        ])
    );
}

#[test]
fn an_upload_sends_only_the_files_whose_names_are_free_and_says_how_far_it_is() {
    let Some(plan) = node_value(
        "commander.js",
        "m.uploadPlan(['a.txt', 'b.txt', 'c.txt'], ['b.txt', 'notes'])",
    ) else {
        return;
    };
    assert_eq!(
        plan,
        json!({
            "goes": [0, 2],
            "kept": [{ "name": "b.txt", "reason": "an item of that name is here already" }]
        })
    );
    let words = node_value(
        "commander.js",
        "[m.filesInWords('Uploaded', {items:1,bytes:12000000}, {items:3,bytes:52400000}, 20), \
          m.filesInWords('Uploaded', {items:0,bytes:0}, {items:1,bytes:2000}, null), \
          m.filesInWords('Uploaded', {items:1,bytes:0}, {items:2,bytes:0}, null), \
          m.filesInWords('Downloaded', {items:0,bytes:500}, {items:1,bytes:2000}, 70)]",
    )
    .unwrap();
    assert_eq!(
        words,
        json!([
            "Uploaded 12.0 MB of 52.4 MB, 40.4 MB to go \u{b7} 1 of 3 files \u{b7} about 20 s left",
            "Uploaded 0 B of 2.0 kB, 2.0 kB to go \u{b7} 0 of 1 file",
            "Uploaded 1 of 2 files",
            "Downloaded 500 B of 2.0 kB, 1.5 kB to go \u{b7} 0 of 1 file \u{b7} about 1 min left"
        ])
    );
}

#[test]
fn an_action_that_is_over_says_how_long_it_took_and_how_fast_it_was() {
    let Some(took) = node_value(
        "commander.js",
        "[0, 99, 100, 640, 1000, 1540, 9949, 9950, 12400, 59600, 72000, 3599000, 7500000, 7200000].map(m.tookInWords)",
    ) else {
        return;
    };
    assert_eq!(
        took,
        json!([
            "no time to speak of",
            "no time to speak of",
            "0.1 s",
            "0.6 s",
            "1.0 s",
            "1.5 s",
            "9.9 s",
            "10 s",
            "12 s",
            "1 min",
            "1 min 12 s",
            "59 min 59 s",
            "2 h 5 min",
            "2 h"
        ])
    );
    let said = node_value(
        "commander.js",
        "[m.sentInWords('Uploaded', ['a.bin', 'b.bin'], 335500000, 72000), \
          m.sentInWords('Downloaded', ['video.mov'], 9000000, 2000), \
          m.sentInWords('Uploaded', ['notes.txt'], 13, 40), \
          m.sentInWords('Uploaded', ['a.bin', 'b.bin'], 335500000, 600), \
          m.sentInWords('Uploaded', ['empty.txt'], 0, 5000), \
          m.sentInWords('Downloaded', ['slow.bin'], 1000, 3000), \
          m.transferredInWords(false, ['a', 'b', 'c'], 52400000, 12000), \
          m.transferredInWords(true, ['video.mov'], 9000000, 2000), \
          m.transferredInWords(true, ['a', 'b', 'c'], 0, 200), \
          m.transferredInWords(false, ['empty.txt'], 0, 40)]",
    )
    .unwrap();
    assert_eq!(
        said,
        json!([
            "Uploaded 2 files, 335.5 MB. It took 1 min 12 s, 4.7 MB per second.",
            "Downloaded video.mov, 9.0 MB. It took 2.0 s, 4.5 MB per second.",
            "Uploaded notes.txt, 13 B. It took no time to speak of.",
            "Uploaded 2 files, 335.5 MB. It took 0.6 s, 559.2 MB per second.",
            "Uploaded empty.txt, 0 B. It took 5.0 s.",
            "Downloaded slow.bin, 1.0 kB. It took 3.0 s, 333 B per second.",
            "Copied 3 items, 52.4 MB. It took 12 s, 4.4 MB per second.",
            "Moved video.mov, 9.0 MB. It took 2.0 s, 4.5 MB per second.",
            "Moved 3 items. It took 0.2 s.",
            "Copied empty.txt. It took no time to speak of."
        ])
    );
}

#[test]
fn how_far_downloads_are_is_summed_from_what_the_commander_tells() {
    // Five files: one the browser has not asked for, one the Commander has not looked at
    // yet, one on its way whose size is not what the listing said, one that went whole,
    // and one that broke.
    let Some(so) = node_value(
        "commander.js",
        "m.downloadsSoFar(\
           [{name:'waits.bin',token:'t1',size:100}, {name:'new.bin',token:'t2',size:200},\
            {name:'runs.bin',token:'t3',size:1000}, {name:'done.bin',token:'t4',size:50},\
            {name:'cut.bin',token:'t5',size:7000}],\
           [{token:'t2',sent:0,total:0,state:{is:'sending'}},\
            {token:'t3',sent:400,total:1200,state:{is:'sending'}},\
            {token:'t4',sent:60,total:60,state:{is:'whole'}},\
            {token:'t5',sent:9,total:7000,state:{is:'broken',error:'the browser stopped taking it'}}])",
    ) else {
        return;
    };
    assert_eq!(
        so,
        json!({
            "bytes": 460,
            "total": 1560,
            "whole": ["done.bin"],
            "kept": [{ "name": "cut.bin", "reason": "the browser stopped taking it" }],
            "notAsked": 1
        })
    );
    // Before anything is told, every file is still to come.
    let nothing = node_value(
        "commander.js",
        "m.downloadsSoFar([{name:'a',token:'t1',size:5},{name:'b',token:'t2',size:7}], [])",
    )
    .unwrap();
    assert_eq!(
        nothing,
        json!({ "bytes": 0, "total": 12, "whole": [], "kept": [], "notAsked": 2 })
    );
}

#[test]
fn a_page_that_ended_well_closes_on_any_key_and_one_that_did_not_on_esc() {
    let Some(ended_well) = node_value(
        "commander.js",
        "[{finished:true, failure:null, result:null}, \
          {finished:true, failure:null, result:{done:2, kept:[]}}, \
          {finished:true, failure:null, result:{moved:1, kept:[{name:'a', reason:'r'}]}}, \
          {finished:true, failure:'Stopped.', result:null}, \
          {finished:false, failure:null, result:null}].map(m.endedWell)",
    ) else {
        return;
    };
    assert_eq!(ended_well, json!([true, true, false, false, false]));

    let Some(closes) = node_value(
        "commander.js",
        "[{key:'a', repeat:false}, {key:'Enter', repeat:false}, {key:'Escape', repeat:false}, \
          {key:'ArrowDown', repeat:false}, {key:' ', repeat:false}, \
          {key:'Enter', repeat:true}, {key:'Shift', repeat:false}, \
          {key:'CapsLock', repeat:false}].map(m.isKeyThatCloses)",
    ) else {
        return;
    };
    assert_eq!(
        closes,
        json!([true, true, true, true, true, false, false, false])
    );
}

#[test]
fn the_lines_of_a_text_are_counted_as_its_parts_come() {
    let Some(counted) = node_value(
        "commander.js",
        "[[], [''], ['one'], ['one\\n'], ['one\\ntwo'], ['one\\n\\n'], \
          ['one\\ntw', 'o\\nthree'], ['one', '\\n'], ['a\\r\\nb\\r\\n']] \
          .map(parts => m.lineCount(parts.reduce(m.linesCounted, {breaks:0, open:false})))",
    ) else {
        return;
    };
    assert_eq!(counted, json!([0, 0, 1, 1, 2, 2, 3, 1, 2]));
}

#[test]
fn raw_is_scrolled_from_nothing_at_its_top_to_all_at_its_end() {
    let Some(shares) = node_value(
        "commander.js",
        "[m.shareScrolled(0, 1200, 5000, 5000), \
          m.shareScrolled(300, 1200, 5000, 5000), \
          m.shareScrolled(1200, 1200, 5000, 5000), \
          m.shareScrolled(1199.4, 1200, 5000, 5000), \
          m.shareScrolled(1198, 1200, 5000, 5000), \
          m.shareScrolled(0, 0, 5000, 5000), \
          m.shareScrolled(0, -12, 5000, 5000), \
          m.shareScrolled(1200, 1200, 2500, 5000), \
          m.shareScrolled(-40, 1200, 5000, 5000), \
          m.shareScrolled(0, 0, 0, 0)].map(m.percentInWords)",
    ) else {
        return;
    };
    // The top is 0% and the end is 100%, and nothing short of the end is: the last pixel is
    // the end, and so is a text that fits in the view, which cannot be scrolled. The end
    // of the first half of a file is 50%.
    assert_eq!(
        shares,
        json!(["0%", "25%", "100%", "100%", "99%", "100%", "100%", "50%", "0%", "100%"])
    );
}

#[test]
fn the_cursor_goes_from_nothing_on_the_first_row_to_all_on_the_last() {
    let Some(shares) = node_value(
        "commander.js",
        "[[0, 1001], [181, 1001], [999, 1001], [1000, 1001], [0, 1], [1, 3]]\
         .map(([cursor, count]) => m.percentInWords(m.shareOfList(cursor, count)))",
    ) else {
        return;
    };
    assert_eq!(shares, json!(["0%", "18%", "99%", "100%", "100%", "50%"]));
}

#[test]
fn hex_has_a_row_for_every_sixteen_bytes() {
    let Some(rows) = node_value("commander.js", "[0, 1, 16, 17, 286000].map(m.rowsOfHex)") else {
        return;
    };
    assert_eq!(rows, json!([0, 1, 1, 2, 17875]));
}

#[test]
fn a_file_under_a_megabyte_has_its_insight_at_once() {
    let Some(at_once) = node_value(
        "commander.js",
        "[0, 999999, 1000000, 5000000].map(m.insightStartsAtOnce)",
    ) else {
        return;
    };
    assert_eq!(at_once, json!([true, true, false, false]));
    let Some(reading) = node_value(
        "commander.js",
        "[m.analyzingInWords('big.iso', 120000000, 2100000000, null), \
          m.analyzingInWords('big.iso', 3000000000, 2100000000, 0)]",
    ) else {
        return;
    };
    // More bytes than the file had when it was listed are not said to be read of it.
    assert_eq!(
        reading,
        json!([
            "Reading big.iso \u{2026} 120.0 MB of 2.1 GB",
            "Reading big.iso \u{2026} 2.1 GB of 2.1 GB \u{b7} a few seconds left"
        ])
    );
}

#[test]
fn an_insight_says_what_was_counted_in_words() {
    let Some(shares) = node_value(
        "commander.js",
        "[[0, 10], [5, 10], [10, 10], [1, 100000], [99999, 100000], [1234, 10000]]\
         .map(pair => m.countWithShare(pair[0], pair[1]))",
    ) else {
        return;
    };
    // Some is not said to be 0.0%, and nearly all not to be 100.0%.
    assert_eq!(
        shares,
        json!([
            "none",
            "5 (50.0%)",
            "10 (100%)",
            "1 (under 0.1%)",
            "99,999 (over 99.9%)",
            "1,234 (12.3%)"
        ])
    );
    let Some(endings) = node_value(
        "commander.js",
        "[{lf:3,crlf:0,cr:0}, {lf:0,crlf:7,cr:0}, {lf:0,crlf:0,cr:2}, {lf:1200,crlf:2,cr:0}, {lf:0,crlf:0,cr:0}]\
         .map(m.lineEndingsInWords)",
    ) else {
        return;
    };
    assert_eq!(
        endings,
        json!([
            "LF, as on Unix and macOS",
            "CRLF, as on Windows",
            "CR, as on the classic Mac",
            "mixed: 1,200 LF, 2 CRLF",
            "none: it is one line"
        ])
    );
    let Some(indentation) = node_value(
        "commander.js",
        "[[0, 0], [3, 0], [0, 1], [1, 1200]].map(pair => m.indentationInWords(\
         {lines_beginning_with_tab: pair[0], lines_beginning_with_space: pair[1]}))",
    ) else {
        return;
    };
    assert_eq!(
        indentation,
        json!([
            "none",
            "tabs, on 3 lines",
            "spaces, on 1 line",
            "mixed: 1 line begins with a tab, 1,200 with a space"
        ])
    );
    let Some(entropy) = node_value(
        "commander.js",
        "[0, 1.5, 4.31, 6.42, 7.99].map(m.entropyInWords)",
    ) else {
        return;
    };
    assert_eq!(
        entropy,
        json!([
            "0.00 bits per byte: every byte is the same",
            "1.50 bits per byte: few different bytes, or the same ones over and over",
            "4.31 bits per byte: as text has, and data that is not packed",
            "6.42 bits per byte: dense, as a program or packed data is",
            "7.99 bits per byte, close to the 8 a byte can hold: compressed or encrypted, by the look of it"
        ])
    );
    let Some(encodings) = node_value(
        "commander.js",
        "['ascii', 'utf8_with_mark', 'utf16_big_endian', 'no_text'].map(m.encodingInWords)",
    ) else {
        return;
    };
    assert_eq!(
        encodings,
        json!([
            "Text in ASCII",
            "Text in UTF-8, with a byte-order mark at its start",
            "Text in UTF-16, big-endian, by the byte-order mark at its start",
            "No text"
        ])
    );
}

#[test]
fn an_insight_sets_the_name_of_a_file_against_what_its_bytes_say() {
    let Some(fits) = node_value(
        "commander.js",
        "(() => { const png = fits => ({what: 'a PNG image', usual_endings: ['png', 'apng'], name_fits: fits}); \
         return [m.nameFitInWords('photo.png', png(true)), m.nameFitInWords('photo.jpg', png(false)), \
         m.nameFitInWords('photo', png(false)), \
         m.nameFitInWords('run', {what: 'a script', usual_endings: [], name_fits: null}), \
         m.nameFitInWords('a.bin', {what: 'a zip archive', usual_endings: ['zip', 'docx', 'xlsx', 'pptx', 'odt'], name_fits: false})]; })()",
    ) else {
        return;
    };
    assert_eq!(
        fits,
        json!([
            "ends in .png, as the names of such files do",
            "ends in .jpg; such files usually end in .png, .apng",
            "has no ending; such files usually end in .png, .apng",
            null,
            "ends in .bin; such files usually end in .zip, .docx, .xlsx, .pptx and others"
        ])
    );
    let Some(endings) = node_value(
        "commander.js",
        "['a.tar.GZ', 'Makefile', '.bashrc', 'odd.'].map(m.endingOfName)",
    ) else {
        return;
    };
    assert_eq!(endings, json!(["gz", null, null, null]));
}

/// What `insightSections` shows of a file, with the checksums left out: for each section its
/// title, its facts, and its strings.
fn insight_shown(name: &str, size: u64, found: &str) -> Option<Value> {
    node_value(
        "commander.js",
        &format!(
            "(() => {{ const sums = {{crc32: 'c', md5: 'm', sha1: 's1', sha256: 's256', sha512: 's512'}}; \
             const bytes = {{entropy: 4.31, zeros: 0, printable: 80, different: 29, histogram: new Array(256).fill(0)}}; \
             return m.insightSections('{name}', {size}, Object.assign({{checksums: sums, bytes}}, {found})) \
             .map(section => [section.title, section.facts.filter(fact => fact[2] !== 'copy'), section.strings || null]); }})()"
        ),
    )
}

#[test]
fn an_insight_shows_the_sections_a_file_has() {
    // The checksums come first, each with the button that copies it.
    let Some(sums) = node_value(
        "commander.js",
        "m.insightSections('empty', 0, {checksums: {crc32: 'c', md5: 'm', sha1: 's1', sha256: 's256', sha512: 's512'}})[0]",
    ) else {
        return;
    };
    assert_eq!(
        sums,
        json!({"title": "Checksums", "facts": [
            ["CRC-32", "c", "copy"],
            ["MD5", "m", "copy"],
            ["SHA-1", "s1", "copy"],
            ["SHA-256", "s256", "copy"],
            ["SHA-512", "s512", "copy"]
        ]})
    );
    // An empty file has nothing else to say.
    let Some(empty) = insight_shown(
        "empty",
        0,
        "{kind: null, encoding: 'ascii', text: null, strings: null}",
    ) else {
        return;
    };
    assert_eq!(
        empty,
        json!([
            ["Checksums", [], null],
            [
                "What it is",
                [[
                    "Content",
                    "none: the file is empty, and these are the checksums of no bytes"
                ]],
                null
            ]
        ])
    );
    // A text has its text counted, and no strings.
    let Some(text) = insight_shown(
        "mixed.txt",
        88,
        "{kind: null, encoding: 'utf8', strings: null, text: {lines: 6, words: 15, characters: 83, \
         longest_line: 19, blank_lines: 1, lines_ending_in_space: 1, lines_beginning_with_tab: 1, \
         lines_beginning_with_space: 1, beyond_ascii: 3, control_characters: 0, \
         line_endings: {lf: 3, crlf: 2, cr: 0}, ends_with_line_break: false}}",
    ) else {
        return;
    };
    assert_eq!(
        text,
        json!([
            ["Checksums", [], null],
            [
                "What it is",
                [
                    [
                        "Begins like",
                        "nothing the Commander knows by its first bytes"
                    ],
                    ["Reads as", "Text in UTF-8"],
                    ["Line endings", "mixed: 3 LF, 2 CRLF"],
                    ["Ends with", "no line break"]
                ],
                null
            ],
            [
                "Text",
                [
                    ["Lines", "6"],
                    ["Words", "15"],
                    ["Characters", "83"],
                    ["Longest line", "19 characters"],
                    ["Blank lines", "1"],
                    ["Space at line ends", "on 1 line"],
                    [
                        "Indentation",
                        "mixed: 1 line begins with a tab, 1 with a space"
                    ],
                    ["Beyond ASCII", "3 characters"],
                    ["Control characters", "none"]
                ],
                null
            ],
            [
                "Bytes",
                [
                    [
                        "Entropy",
                        "4.31 bits per byte: as text has, and data that is not packed"
                    ],
                    ["Different values", "29 of 256"],
                    ["Zero bytes", "none"],
                    ["Printable", "80 (90.9%)"]
                ],
                null
            ]
        ])
    );
    // Bytes that are no text have their strings, and a name that says another kind than the
    // bytes is something to look at.
    let Some(image) = insight_shown(
        "photo.jpg",
        350,
        "{kind: {what: 'a PNG image', usual_endings: ['png', 'apng'], name_fits: false}, \
         encoding: 'no_text', text: null, strings: {count: 50, first: ['IHDR__', 'second']}}",
    ) else {
        return;
    };
    assert_eq!(
        image[1],
        json!([
            "What it is",
            [
                ["Begins like", "a PNG image"],
                [
                    "Its name",
                    "ends in .jpg; such files usually end in .png, .apng",
                    "warning"
                ],
                ["Reads as", "No text"]
            ],
            null
        ])
    );
    assert_eq!(
        image[3],
        json!([
            "Strings",
            [[
                "Runs",
                "50 runs of 6 or more printable characters; the first 2 are shown"
            ]],
            ["IHDR__", "second"]
        ])
    );
}

#[test]
fn of_what_is_dropped_on_a_panel_the_files_are_uploaded() {
    let Some(carried) = node_value(
        "commander.js",
        "[['Files'], ['text/plain', 'Files'], ['text/plain', 'text/html'], [], undefined].map(m.carriesFiles)",
    ) else {
        return;
    };
    // Text that is dragged within the page is no upload.
    assert_eq!(carried, json!([true, true, false, false, false]));
    let Some(plan) = node_value(
        "commander.js",
        "m.droppedPlan([{name:'a.txt', directory:false}, {name:'photos', directory:true}, {name:'b.txt', directory:false}])",
    ) else {
        return;
    };
    assert_eq!(
        plan,
        json!({
            "files": [0, 2],
            "kept": [{ "name": "photos", "reason": "it is a directory, and an upload sends files" }]
        })
    );
}

#[test]
fn favorites_is_there_where_the_host_keeps_favorites() {
    // [id, label, available, why, asksFirst, atOnce] of Favorites.
    let last = |situation: &str| {
        node_value(
            "commander.js",
            &format!(
                "m.actionChoices({{destination:null,sameDirectory:false,onThisMachine:true,{situation}}})\
                 .slice(19).map(choice => [choice.id, choice.label, choice.available, choice.why, choice.asksFirst, choice.atOnce])[0]"
            ),
        )
    };
    // It is about where a panel is, so it needs no item, and is there from the inspector too.
    let Some(kept) = last("where:'files',count:0,favorites:true") else {
        return;
    };
    assert_eq!(
        kept,
        json!(["favorites", "Favorites", true, null, false, false])
    );
    assert_eq!(
        last("where:'inspector',count:1,favorites:true").unwrap()[2],
        json!(true)
    );
    // A page whose host keeps no favorites says so.
    assert_eq!(
        last("where:'files',count:1,favorites:false").unwrap(),
        json!([
            "favorites",
            "Favorites",
            false,
            "The page this Commander is on keeps no favorites.",
            false,
            false
        ])
    );
}

#[test]
fn what_a_host_answers_is_read_as_favorites_with_a_name_and_an_absolute_path() {
    let Some(read) = node_value(
        "commander.js",
        "[\
           m.favoritesOf({favorites:[{id:'a',name:'Documents',path:'/Users/you/Documents'},\
                                      {name:'',path:'/no/name'},{name:'Relative',path:'not/absolute'},\
                                      {name:7,path:'/a'},null,'text',{name:'Music',path:'/Users/you/Music',more:1}],\
                          settings:'/settings/commander'}),\
           m.favoritesOf({favorites:[]}),\
           m.favoritesOf({favorites:[],settings:'//elsewhere.example/settings'}).settings,\
           m.favoritesOf({favorites:[],settings:'https://elsewhere.example/'}).settings,\
           m.favoritesOf({favorites:'none'}), m.favoritesOf({}), m.favoritesOf(null), m.favoritesOf([])\
         ]",
    ) else {
        return;
    };
    assert_eq!(
        read,
        json!([
            // What is no favorite is left out, and a favorite is its name and its path alone.
            {
                "favorites": [
                    { "name": "Documents", "path": "/Users/you/Documents" },
                    { "name": "Music", "path": "/Users/you/Music" }
                ],
                "settings": "/settings/commander"
            },
            { "favorites": [], "settings": null },
            // Only an address on the host itself is linked to.
            null,
            null,
            // An answer that is no list of favorites is none at all.
            null,
            null,
            null,
            null
        ])
    );
}

#[test]
fn typed_letters_narrow_the_favorites_and_the_choice_follows() {
    let favorites = "[{name:'Documents',path:'/d'},{name:'Old downloads',path:'/o'},\
                      {name:'Music',path:'/m'},{name:'downloads',path:'/w'}]";
    let Some(shown) = node_value(
        "commander.js",
        &format!(
            "['', 'd', 'do', 'DOW', 'mu', 'q'].map(typed => m.favoritesShown({favorites}, typed))"
        ),
    ) else {
        return;
    };
    // The places are those in the host's order, which a row keeps as its key.
    assert_eq!(
        shown,
        json!([[0, 1, 2, 3], [0, 1, 3], [0, 1, 3], [1, 3], [2], []])
    );
    let chosen = node_value(
        "commander.js",
        &format!(
            "[['do', 1], ['dow', 0], ['ow', 0], ['ow', 3], ['mu', 0], ['', 2], ['q', 0], ['d', 3]]\
             .map(([typed, chosen]) => m.favoriteAfterTyping({favorites}, typed, chosen))"
        ),
    )
    .unwrap();
    assert_eq!(
        chosen,
        json!([
            0,  // "do" begins Documents, though Old downloads was chosen and has the letters
            3,  // "dow" begins downloads
            1,  // no name begins with "ow": the first that is shown
            3,  // ... and the choice stays where it is while it is shown
            2,  // Music is all that is left
            2,  // nothing typed: the choice stays
            -1, // nothing is shown
            3   // the chosen one begins with the letter, so it stays, though Documents does too
        ])
    );
}

#[test]
fn the_arrows_move_the_choice_among_the_favorites_that_are_shown() {
    let favorites = "[{name:'Documents',path:'/d'},{name:'Old downloads',path:'/o'},\
                      {name:'Music',path:'/m'},{name:'downloads',path:'/w'}]";
    let Some(moved) = node_value(
        "commander.js",
        &format!(
            "[['', 0, 1], ['', 0, -1], ['', 3, 1], ['', 1, 8], ['', 2, -8], ['d', 1, 1], ['d', 3, -1],\
              ['d', 2, 1], ['q', 0, 1]]\
             .map(([typed, chosen, steps]) => m.favoriteAfterMoving({favorites}, typed, chosen, steps))"
        ),
    ) else {
        return;
    };
    assert_eq!(
        moved,
        json!([
            1, // down one
            0, // it stops at the first
            3, // and at the last
            3, // a page down ends at the last
            0, // a page up at the first
            3, // Music is not shown for "d", so it is passed over
            1, 0,  // from one that is not shown: the first that is
            -1  // nothing is shown
        ])
    );
}

#[test]
fn size_groups_keep_equal_files_together_and_ignore_items_without_a_file_size() {
    let Some(value) = node_value(
        "commander.js",
        "(() => {
            const bins = sizes => m.sizeBins([{kind:'dir', size:9}, {kind:'other', size:1},
                ...sizes.map(size => ({kind:'file', size}))]);
            return [[null], [0,0], [20,0], [20,2,2,2,0,1000000]].map(bins);
        })()",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            {"smallest":null, "medium":null, "biggest":null},
            {"smallest":{"min":0,"max":0,"count":2}, "medium":null, "biggest":null},
            {"smallest":{"min":0,"max":0,"count":1}, "medium":null, "biggest":{"min":20,"max":20,"count":1}},
            {"smallest":{"min":0,"max":0,"count":1}, "medium":{"min":2,"max":2,"count":3},
             "biggest":{"min":20,"max":1000000,"count":2}}
        ])
    );
}

#[test]
fn the_size_filter_works_with_the_name_filter_and_keeps_the_order_and_way_up() {
    let Some(value) = node_value(
        "commander.js",
        "(() => {
            const listed = [{kind:'dir',name:'docs'}, ...[5,3,6,2,4,1].map(size =>
                ({kind:'file', size, name:'file' + size}))];
            const panel = {listed, parent:'/', sort:'size', sizeBins:m.sizeBins(listed)};
            const names = sizeFilter => m.rowsInOrder({...panel, sizeFilter}).map(row => row.name);
            const groups = ['smallest', 'medium', 'biggest'].map(names);
            panel.filter = {kind:'all', mode:'fuzzy', text:'f3'};
            return [groups, names('medium'), names('smallest'), names('all')];
        })()",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            [
                ["..", "file2", "file1"],
                ["..", "file4", "file3"],
                ["..", "file6", "file5"]
            ],
            ["..", "file3"],
            [".."],
            ["..", "file3"]
        ])
    );
}

#[test]
fn a_panel_filters_its_list_on_auto_unless_the_browser_kept_another_choice() {
    let Some(value) = node_value(
        "commander.js",
        "[m.FILTER_USES.map(use => use.id), \
          ['auto', 'off', 'on', 'never', '', null, undefined, 3].map(m.filterUseKept)]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            ["auto", "off", "on"],
            ["auto", "off", "on", "auto", "auto", "auto", "auto", "auto"]
        ])
    );
}

#[test]
fn what_is_typed_in_a_list_makes_the_name_it_is_filtered_by() {
    let Some(value) = node_value(
        "commander.js",
        "[['', 'a'], ['a', 'B'], ['ab', 'æ'], ['ab', 'я'], ['ab', 'Backspace'], ['a', 'Backspace'], \
          ['', 'Backspace'], ['ab', '1'], ['ab', ' '], ['ab', '.'], ['ab', 'Enter'], ['ab', 'ArrowDown'], \
          ['ab', 'Shift'], ['a\u{1F600}', 'Backspace'], ['', '7'], ['a', '٣']] \
           .map(([typed, key]) => m.nameAfterKey(typed, key))",
    ) else {
        return;
    };
    // In the order of the keys above: a letter is added, of any alphabet; Backspace
    // takes the last one back, and the last of all leaves no name, which hides the
    // bar; with nothing typed Backspace takes nothing back; a digit is of a name as
    // a letter is; Space opens the inspector, so it types nothing; a sign that is
    // usual in names is typed; the keys that move in the list type nothing; a
    // character of two code units is taken back whole; a name can begin with a
    // digit, and a digit is one in any script.
    assert_eq!(
        value,
        json!([
            "a", "aB", "abæ", "abя", "a", "", null, "ab1", null, "ab.", null, null, null, "a", "7",
            "a٣"
        ])
    );
}

// The signs a list takes as typed are the ones that are usual in names. Space
// and ? are keys of the Commander, and a slash is in no name.
#[test]
fn the_signs_of_names_are_typed_in_a_list_and_the_keys_of_the_commander_are_not() {
    let Some(value) = node_value(
        "commander.js",
        "[['.', '_', '-', '+', ',', '@', '(', ')'].map(key => m.nameAfterKey('a', key)), \
          [' ', '?', '/', '[', '{', 'Tab', 'Dead'].map(key => m.nameAfterKey('a', key)), \
          ['.', '_', '-'].every(sign => m.NAME_SIGNS.includes(sign)), \
          m.nameAfterKey('', '.'), m.nameAfterKey('.g', 'Backspace')]",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            ["a.", "a_", "a-", "a+", "a,", "a@", "a(", "a)"],
            [null, null, null, null, null, null, null],
            true,
            ".",
            "."
        ])
    );
}

// What a filter shows of the files is chosen in the filter bar, so the wizard
// has no action for it, whatever the wizard is opened on.
#[test]
fn the_wizard_has_no_action_that_filters() {
    let Some(value) = node_value(
        "commander.js",
        "['files', 'inspector'].map(where => \
           m.actionChoices({where, count:1, destination:'/a', sameDirectory:false}) \
            .some(choice => choice.id === 'filter' || choice.label === 'Filter'))",
    ) else {
        return;
    };
    assert_eq!(value, json!([false, false]));
}

#[test]
fn thumbnails_are_shown_and_taken_away_by_the_same_choice() {
    let Some(value) = node_value(
        "commander.js",
        "[false, true].map(thumbnails => { const one = m.actionChoices({where:'files',count:0,destination:null,thumbnails})\
           .find(choice => choice.id === 'thumbnails'); return [one.available, one.atOnce, one.detail]; })",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            [true, true, "shows the images here as small pictures"],
            [true, true, "lists the items in rows again"]
        ])
    );
}

#[test]
fn the_viewer_goes_through_the_files_that_are_images() {
    let Some(value) = node_value(
        "commander.js",
        "m.imagesOf([{name:'..',kind:'up'}, {name:'a.PNG',kind:'file'}, {name:'b.png',kind:'dir'},\
           {name:'c.txt',kind:'file'}, {name:'d.jpg',kind:'file',broken:true}, {name:'e.webp',kind:'file'}])\
         .map(row => row.name)",
    ) else {
        return;
    };
    assert_eq!(value, json!(["a.PNG", "e.webp"]));
}

#[test]
fn the_arrows_go_among_tiles_as_they_stand_in_lines() {
    let Some(value) = node_value(
        "commander.js",
        "[['ArrowLeft', 5, 4], ['ArrowRight', 5, 4], ['ArrowUp', 5, 4], ['ArrowDown', 5, 4],\
          ['ArrowUp', 2, 4], ['ArrowUp', 0, 1], ['Enter', 5, 4]].map(one => m.stepAmongTiles(...one))",
    ) else {
        return;
    };
    // Up from the first line stays; in a list with one in a line it goes past the start, where
    // Shift selects the first row.
    assert_eq!(value, json!([4, 6, 1, 9, 2, -1, null]));
}

#[test]
fn a_small_picture_keeps_its_shape_and_is_never_larger_than_the_image() {
    let Some(value) = node_value(
        "commander.js",
        "[[4000, 3000], [3000, 4000], [100, 50], [9000, 3]].map(([w, h]) => {\
           const size = m.thumbnailSize(w, h, 256); return [size.width, size.height]; })",
    ) else {
        return;
    };
    assert_eq!(value, json!([[256, 192], [192, 256], [100, 50], [256, 1]]));
}

#[test]
fn size_bars_are_on_or_off_and_compare_needs_two_directories() {
    // [available, why, atOnce, detail] of Size bars and Compare.
    let last_two = |situation: &str| {
        node_value(
            "commander.js",
            &format!(
                "m.actionChoices({{where:'files',count:0,destination:null,onThisMachine:true,{situation}}})\
                 .slice(20, 22).map(choice => [choice.available, choice.why, choice.atOnce, choice.detail])"
            ),
        )
    };
    let Some(plain) = last_two("sizeBars:false") else {
        return;
    };
    assert_eq!(
        plain,
        json!([
            [true, null, true, "shows what takes up the space here"],
            [
                true,
                null,
                false,
                "left panel \u{2194} right panel, and what differs"
            ]
        ])
    );
    let same = last_two("sizeBars:true,sameInBoth:true").unwrap();
    assert_eq!(same[0][3], json!("takes the bars away"));
    assert_eq!(same[1][1], json!("Both panels list the same directory."));
    let unlisted = last_two("unlisted:true,sameInBoth:true").unwrap();
    assert_eq!(
        unlisted[1][1],
        json!("One of the panels lists no directory.")
    );
}

/// A comparison as the Commander answers it, for the page's functions about one.
const A_COMPARISON: &str = "{groups:{only_left:{items:2,bytes:8},only_right:{items:0,bytes:0},\
    newer_left:{items:0,bytes:0},newer_right:{items:1,bytes:5},different:{items:0,bytes:0},\
    same:{items:3,bytes:9}},differences:[{},{}],not_listed:1200,unread:1,left_out:2,by_date_only:1}";

#[test]
fn a_comparison_is_said_in_words_and_its_groups_are_gone_through() {
    let Some(words) = node_value(
        "commander.js",
        &format!("['date', 'contents'].map(by => m.comparisonInWords({A_COMPARISON}, by))"),
    ) else {
        return;
    };
    let rest = "2 directories on another disk or in the cloud were left out. \
                1 directory or item could not be read. \
                The first 2 differences are listed; there are 1,200 more.";
    assert_eq!(
        words,
        json!([
            format!("3 items differ, and 3 are the same. {rest}"),
            format!(
                "3 items differ, and 3 are the same. 1 file was judged by size and date, being in \
                 the cloud or not readable. {rest}"
            )
        ])
    );
    // All of them, then the groups that hold differences, and round again; the same is none.
    let round = node_value(
        "commander.js",
        &format!(
            "[[null,1],['only_left',1],['newer_right',1],[null,-1]]\
             .map(([shown, step]) => m.groupAfter({A_COMPARISON}, shown, step))"
        ),
    );
    assert_eq!(
        round,
        Some(json!(["only_left", "newer_right", null, "newer_right"]))
    );
}

#[test]
fn a_comparison_is_kept_while_the_panels_are_at_one_place_below_what_was_compared() {
    let Some(kept) = node_value(
        "commander.js",
        "[['/a','/b'], ['/a/x/y','/b/x/y'], ['/a/x','/b'], ['/b','/a'], ['/ab/x','/b/x'], ['/c','/c']]\
         .map(([left, right]) => m.isComparisonOf({left:'/a',right:'/b'}, left, right))",
    ) else {
        return;
    };
    assert_eq!(kept, json!([true, true, false, false, false, false]));
    assert_eq!(
        node_value(
            "commander.js",
            "[m.placeOfDifference('/a','top.txt'), m.placeOfDifference('/a','x/y.txt'), m.placeOfDifference('/','x/y.txt')]"
        ),
        Some(json!([
            { "directory": "/a", "name": "top.txt" },
            { "directory": "/a/x", "name": "y.txt" },
            { "directory": "/x", "name": "y.txt" }
        ]))
    );
}

/// The colored stretches of `text` as the worker finds them, as `[kind, stretch]`, or `None`
/// without node.
fn colors_of(grammar: &str, text: &str) -> Option<Value> {
    let text = serde_json::to_string(text).expect("a text as JSON");
    let library = web_directory().join("vendor/highlight.min.js");
    let library = serde_json::to_string(library.to_str().expect("a UTF-8 path")).expect("a path");
    node_value(
        "commander-colors.js",
        &format!(
            "(() => {{ const hljs = require('vm').runInThisContext(\
               require('fs').readFileSync({library}, 'utf8') + ';hljs');\
             const text = {text}, spans = m.spansOf(hljs, '{grammar}', text), found = [];\
             for (let i = 0; i < spans.length; i += 3)\
               found.push([m.KINDS[spans[i + 2]], text.slice(spans[i], spans[i + 1])]);\
             return found; }})()"
        ),
    )
}

#[test]
fn every_language_has_a_grammar_and_no_two_have_the_same_file() {
    let library = web_directory().join("vendor/highlight.min.js");
    let library = serde_json::to_string(library.to_str().expect("a UTF-8 path")).expect("a path");
    let Some(value) = node_value(
        "languages.json",
        &format!(
            "(() => {{ const hljs = require('vm').runInThisContext(\
               require('fs').readFileSync({library}, 'utf8') + ';hljs');\
             const own = ['csv', 'jsonl', 'diff', 'dockerfile'];\
             const twice = all => all.filter((one, i) => all.indexOf(one) !== i);\
             return [m.filter(one => !own.includes(one.grammar) && !hljs.getLanguage(one.grammar)),\
               twice(m.map(one => one.id)), twice(m.flatMap(one => one.endings)),\
               twice(m.flatMap(one => one.names)),\
               m.flatMap(one => one.endings).filter(one => one !== one.toLowerCase() || one.includes('.'))]; }})()"
        ),
    ) else {
        return;
    };
    assert_eq!(value, json!([[], [], [], [], []]));
}

#[test]
fn a_file_is_in_the_language_its_name_or_else_its_first_line_says() {
    let list = web_directory().join("languages.json");
    let list = serde_json::to_string(list.to_str().expect("a UTF-8 path")).expect("a path");
    for (name, start, language) in [
        ("notes.md", "", Some("markdown")),
        ("DATA.JSON", "", Some("json")),
        ("events.ndjson", "", Some("jsonl")),
        ("logo.svg", "", Some("xml")),
        ("Cargo.toml", "", Some("toml")),
        ("Cargo.lock", "", Some("toml")),
        ("Pipfile", "", Some("toml")),
        ("Pipfile.lock", "", Some("json")),
        ("Dockerfile", "", Some("dockerfile")),
        ("Dockerfile.dev", "", Some("dockerfile")),
        ("makefile", "", Some("makefile")),
        (".env", "", Some("ini")),
        (".env.local", "", Some("ini")),
        ("config.yaml.example", "", Some("yaml")),
        ("settings.json~", "", Some("json")),
        ("build", "#!/usr/bin/env python3\n", Some("python")),
        ("build", "#!/bin/zsh\n", Some("shell")),
        ("changes", "diff --git a/x b/x\n", Some("diff")),
        ("feed", "<?xml version=\"1.0\"?>", Some("xml")),
        // The name goes before the first line.
        ("page.txt.md", "#!/bin/sh\n", Some("markdown")),
        ("notes.txt", "# not a comment\n", None),
        ("json", "", None),
        // One that is off is no language, and nothing takes its place.
        ("main.swift", "", None),
        ("main.c", "", None),
    ] {
        let start = serde_json::to_string(start).expect("a text as JSON");
        let Some(value) = node_value(
            "commander.js",
            &format!(
                "(m.languageOf('{name}', {start}, m.languagesOn(require({list}), {{}})) || {{}}).id || null"
            ),
        ) else {
            return;
        };
        assert_eq!(value, json!(language), "{name}");
    }
}

#[test]
fn a_choice_switches_a_language_on_or_off_and_the_others_are_as_listed() {
    let Some(value) = node_value(
        "commander.js",
        "(() => { const list = [{id:'a', on:true}, {id:'b', on:true}, {id:'c', on:false}, {id:'d', on:false}];\
           return [{}, {b:false, c:true, gone:true}, null].map(choices =>\
             m.languagesOn(list, choices).map(one => one.id).join('')); })()",
    ) else {
        return;
    };
    assert_eq!(value, json!(["ab", "ac", "ab"]));
}

#[test]
fn the_columns_of_a_table_have_colors_and_quotes_hold_a_field_together() {
    let Some(value) = colors_of("csv", "id,name,note\n1,\"a, \"\"b\"\"\nc\",z\n") else {
        return;
    };
    // The first column is in the color of plain text.
    assert_eq!(
        value,
        json!([
            ["column-1", "name"],
            ["column-2", "note"],
            ["column-1", "\"a, \"\"b\"\"\nc\""],
            ["column-2", "z"]
        ])
    );
    let value = colors_of("csv", "a;b\n1;2,5\n").expect("node");
    assert_eq!(value, json!([["column-1", "b"], ["column-1", "2,5"]]));
    let value = colors_of("csv", "a\tb\n").expect("node");
    assert_eq!(value, json!([["column-1", "b"]]));
}

#[test]
fn a_broken_line_of_json_lines_does_not_color_the_next() {
    let Some(value) = colors_of("jsonl", "{\"a\": \"cut\n{\"b\": 2}\n") else {
        return;
    };
    assert_eq!(
        value,
        json!([
            ["attr", "\"a\""],
            ["string", "\"cut"],
            ["attr", "\"b\""],
            ["number", "2"]
        ])
    );
}

#[test]
fn a_line_of_a_hunk_is_told_by_its_first_character_alone() {
    let Some(value) = colors_of(
        "diff",
        "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@ fn a\n same\n--- old\n+++ new\n@@ -9 +9 @@\n-1\n+2\n",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            ["title", "diff --git a/x b/x"],
            ["comment", "index 1..2 100644"],
            ["title", "--- a/x"],
            ["title", "+++ b/x"],
            ["meta", "@@ -1,2 +1,2 @@"],
            ["comment", " fn a"],
            ["deletion", "--- old"],
            ["addition", "+++ new"],
            ["meta", "@@ -9 +9 @@"],
            ["deletion", "-1"],
            ["addition", "+2"]
        ])
    );
}

#[test]
fn the_languages_of_the_library_and_a_dockerfile_are_colored() {
    for (grammar, text, expected) in [
        (
            "json",
            "{\"a\": [1, true]}",
            json!([["attr", "\"a\""], ["number", "1"], ["keyword", "true"]]),
        ),
        (
            "ini",
            "[a]\nb = \"c\" # d\n",
            json!([
                ["section", "[a]"],
                ["attr", "b"],
                ["string", "\"c\""],
                ["comment", "# d"]
            ]),
        ),
        (
            "dockerfile",
            "FROM rust:1 AS build\nCOPY --from=build /a /b\n",
            json!([
                ["keyword", "FROM"],
                ["keyword", "AS"],
                ["keyword", "COPY"],
                ["attr", "--from"]
            ]),
        ),
        ("no-such-grammar", "text", json!([])),
    ] {
        let Some(value) = colors_of(grammar, text) else {
            return;
        };
        assert_eq!(value, expected, "{grammar}");
    }
}

#[test]
fn a_part_has_the_stretches_from_where_it_begins() {
    let Some(value) = node_value(
        "commander-colors.js",
        "m.spansFrom([0, 4, 1, 6, 12, 2, 14, 15, 3], 10)",
    ) else {
        return;
    };
    // The comment that began in the part before goes on at the start of this one.
    assert_eq!(value, json!([0, 2, 2, 4, 5, 3]));
}

#[test]
fn every_kind_of_a_colored_stretch_has_its_color() {
    let Some(kinds) = node_value("commander-colors.js", "m.KINDS") else {
        return;
    };
    let styles = std::fs::read_to_string(web_directory().join("commander.css")).expect("the CSS");
    for kind in kinds.as_array().expect("a list") {
        let class = format!(".hljs-{}", kind.as_str().expect("a name"));
        let colored = styles.match_indices(&class).any(|(at, _)| {
            !styles[at + class.len()..]
                .starts_with(|next: char| next.is_alphanumeric() || "-_".contains(next))
        });
        assert!(colored, "{class}");
    }
}

#[test]
fn the_parts_of_a_file_are_put_together_and_have_a_share() {
    let Some(value) = node_value(
        "commander-charts.js",
        "(() => { const runs = m.runsOfParts({part_length:100, parts:['text','text','dense','text']}, 350);\
           return [runs, m.sharesOfParts(runs, 350), m.percent(0.004), m.percent(0.5), m.percent(0)]; })()",
    ) else {
        return;
    };
    assert_eq!(
        value[0],
        json!([
            { "kind": "text", "from": 0, "to": 200, "parts": 2 },
            { "kind": "dense", "from": 200, "to": 300, "parts": 1 },
            { "kind": "text", "from": 300, "to": 350, "parts": 1 }
        ])
    );
    assert_eq!(value[1][0][0], json!("text"));
    assert_eq!(value[1][1][0], json!("dense"));
    assert!((value[1][0][1].as_f64().unwrap() - 250.0 / 350.0).abs() < 1e-9);
    assert_eq!(value[2], json!("under 1%"));
    assert_eq!(value[3], json!("50%"));
    assert_eq!(value[4], json!("0%"));
}

#[test]
fn a_bar_of_a_timeline_says_when_and_how_many_lines() {
    let Some(words) = node_value(
        "commander-charts.js",
        "(() => { const t = {start:915184800, step:600, lines:[1,1200], errors:[0,1], without_year:false};\
           return [m.barInWords(t, 0), m.barInWords(t, 1), m.barInWords({...t, step:86400, without_year:true}, 0),\
             m.stepInWords(1), m.stepInWords(600), m.stepInWords(7*86400)]; })()",
    ) else {
        return;
    };
    assert_eq!(
        words,
        json!([
            "1999-01-01 10:00: 1 line",
            "1999-01-01 10:10: 1,200 lines, 1 speaks of an error",
            "01-01: 1 line",
            "1 second",
            "10 minutes",
            "7 days"
        ])
    );
}

#[test]
fn the_days_are_laid_out_by_year_and_the_most_files_are_the_darkest() {
    let Some(years) = node_value(
        "commander-charts.js",
        "m.yearsOf([{day:10592,files:2},{day:10600,files:3},{day:10957,files:1}], 1)\
         .map(year => [year.year, year.length, year.offset, year.files, year.days.length])",
    ) else {
        return;
    };
    // The first day of 1999 was a Friday, that of 2000 a Saturday; weeks begin on Monday here.
    assert_eq!(years, json!([[2000, 366, 5, 1, 1], [1999, 365, 4, 5, 2]]));
    assert_eq!(
        node_value(
            "commander-charts.js",
            "[[1,1],[1,1000],[10,1000],[100,1000],[1000,1000]].map(([files, most]) => m.shadeOf(files, most))"
        ),
        Some(json!([4, 1, 2, 3, 4]))
    );
}

#[test]
fn the_changes_of_a_clock_are_found_to_the_minute() {
    // An hour ahead, and two hours from the first of April 1999 at one in the morning.
    let Some(zone) = node_value(
        "commander-charts.js",
        "m.zoneInWords(seconds => seconds >= 922928400 ? 120 : 60, 940000000)",
    ) else {
        return;
    };
    assert_eq!(zone, json!("0:60,922928400:120"));
}

#[test]
fn old_files_are_drawn_at_the_left_and_large_ones_at_the_top() {
    let Some(value) = node_value(
        "commander-charts.js",
        "(() => { const day = 86400, now = 915148800;\
           const files = [{path:'old',bytes:1e9,mtime:now-900*day},{path:'new',bytes:1e3,mtime:now-2*day},\
             {path:'empty',bytes:0,mtime:now},{path:'to come',bytes:1e6,mtime:now+day}];\
           const placed = m.placeByAge(files, now, 400, 300), at = name => placed.dots.find(dot => dot.file.path === name);\
           return [placed.dots.length, at('old').x < at('new').x, at('new').x < at('to come').x, at('old').y < at('new').y,\
             placed.dots.every(dot => dot.x >= 0 && dot.x <= 400 && dot.y >= 0 && dot.y <= 300),\
             placed.ages.map(age => age.label), m.nearestDot(placed.dots, at('old').x + 3, at('old').y, 24).file.path,\
             m.nearestDot(placed.dots, 200, -500, 24), m.placeByAge([], now, 400, 300).dots,\
             m.placeByAge([{path:'one',bytes:5,mtime:now-50*day}], now, 400, 300).ages]; })()",
    ) else {
        return;
    };
    assert_eq!(
        value,
        json!([
            3,
            true,
            true,
            true,
            true,
            [
                "1 hour", "6 hours", "1 day", "1 week", "1 month", "3 months", "1 year", "2 years"
            ],
            "old",
            null,
            [],
            [{ "x": 200, "label": "50 days" }]
        ])
    );
}

#[test]
fn what_tells_two_compared_directories_apart_is_said_first() {
    let Some(words) = node_value(
        "commander.js",
        "[['/a/b/left','/a/b/right'], ['/a/b','/a/b/c'], ['/a','/b'], ['/a/x/docs','/a/y/docs']]\
         .map(([left, right]) => m.pairInWords({left, right}))",
    ) else {
        return;
    };
    assert_eq!(
        words,
        json!([
            "left \u{2194} right, in /a/b",
            "b \u{2194} b/c, in /a",
            "/a \u{2194} /b",
            "x/docs \u{2194} y/docs, in /a"
        ])
    );
}

#[test]
fn a_tab_is_called_after_its_directory_and_two_of_one_name_are_told_apart() {
    let Some(labels) = node_value(
        "commander.js",
        "[['/a/docs','/','/b/music'], ['/a/docs','/b/docs','/a/docs'], ['/x/a/docs','/y/a/docs'], \
          ['/docs','/a/docs'], ['']].map(m.tabLabels)",
    ) else {
        return;
    };
    assert_eq!(
        labels,
        json!([
            ["docs", "/", "music"],
            // The same directory twice has one name twice.
            ["a/docs", "b/docs", "a/docs"],
            ["x/a/docs", "y/a/docs"],
            ["docs", "a/docs"],
            ["home"]
        ])
    );
}

#[test]
fn closing_a_tab_shows_the_one_after_it_or_the_one_before_at_the_end() {
    let Some(shown) = node_value(
        "commander.js",
        "[[1,1,3], [2,2,3], [2,0,3], [0,2,3], [0,0,2], [1,1,2]].map(three => m.shownAfterClosing(...three))",
    ) else {
        return;
    };
    assert_eq!(shown, json!([1, 1, 1, 0, 0, 0]));
}

#[test]
fn the_tabs_of_an_earlier_visit_are_there_with_the_asked_directory_shown() {
    let Some(kept) = node_value(
        "commander.js",
        "(() => { const saved = {shown:1, tabs:[{path:'/a',sort:'size',sizeBars:true,thumbnails:true},{path:'/b',sort:'none'},{path:5}]}; \
           return ['/b', '/a', '/c', ''].map(path => { const kept = m.tabsKept(saved, path); \
             return [kept.shown, kept.tabs.map(tab => tab.path)]; }) \
           .concat([m.tabsKept(saved, '/a').tabs, m.tabsKept(null, '/a'), m.tabsKept({shown:7,tabs:[{path:'/a'}]}, '/a').shown, \
             m.tabsKept({tabs:'x'}, '')]); })()",
    ) else {
        return;
    };
    assert_eq!(
        kept,
        json!([
            [1, ["/a", "/b"]],
            [0, ["/a", "/b"]],
            // No tab has the directory: the shown one gets it.
            [1, ["/a", "/c"]],
            [1, ["/a", "/b"]],
            [
                { "path": "/a", "sort": "size", "sizeBars": true, "thumbnails": true },
                { "path": "/b", "sort": "name", "sizeBars": false, "thumbnails": false }
            ],
            { "shown": 0, "tabs": [{ "path": "/a" }] },
            0,
            { "shown": 0, "tabs": [{ "path": "" }] }
        ])
    );
}

#[test]
fn the_only_tab_of_a_panel_cannot_be_closed() {
    let Some(last) = node_value(
        "commander.js",
        "m.actionChoices({where:'files',count:0,destination:null,onlyTab:true}).slice(22, 24)\
         .map(choice => [choice.id, choice.available, choice.why, choice.atOnce])",
    ) else {
        return;
    };
    assert_eq!(
        last,
        json!([
            ["newtab", true, null, true],
            ["closetab", false, "The panel has only this tab.", true]
        ])
    );
}

#[test]
fn the_menu_of_a_tab_offers_what_its_place_and_panel_allow() {
    let Some(rows) = node_value(
        "commander.js",
        "(() => { const off = (...place) => m.tabMenuRows(...place).filter(row => !row.available).map(row => row.id); \
           return [m.tabMenuRows(0, 2, 0).map(row => row.label), off(0,1,0), off(0,3,0), off(1,3,0), off(2,3,0), \
             [0, 1].map(side => m.tabMenuRows(0, 2, side).find(row => row.id === 'side').detail)]; })()",
    ) else {
        return;
    };
    assert_eq!(
        rows,
        json!([
            [
                "Duplicate tab",
                "Move left",
                "Move right",
                "Move side",
                "Close"
            ],
            // The only tab of a panel stays in it.
            ["left", "right", "side", "close"],
            ["left"],
            [],
            ["right"],
            ["to the right panel", "to the left panel"]
        ])
    );
}

#[test]
fn a_symlink_is_put_in_the_other_panel_or_beside_its_item_where_either_can_take_it() {
    let Some(places) = node_value(
        "commander.js",
        "[{where:'files',count:1,destination:'/b'}, \
          {where:'files',count:1,destination:'/b',destinationLocked:true}, \
          {where:'files',count:1,destination:'/b',originLocked:true}, \
          {where:'files',count:1,destination:'/a',sameDirectory:true}, \
          {where:'files',count:1,destination:null,originLocked:true}, \
          {where:'inspector',count:1,destination:'/a'}, \
          {where:'files',count:2,destination:'/b'}] \
         .map(situation => [m.symlinkPlaces(situation).filter(place => !place.why).map(place => place.id).join(), \
           m.actionChoices(situation)[24].why])",
    ) else {
        return;
    };
    assert_eq!(
        places,
        json!([
            ["other,here", null],
            ["here", null],
            ["other", null],
            ["here", null],
            ["", "The Commander may not write in this directory."],
            ["here", null],
            [
                "other,here",
                "A symlink leads to one item, and 2 are selected."
            ]
        ])
    );
}

#[test]
fn a_symlink_is_offered_the_name_of_its_item_where_that_is_free() {
    let Some(names) = node_value(
        "commander.js",
        "[m.symlinkName('notes.txt', false, []), \
          m.symlinkName('notes.txt', false, ['notes.txt']), \
          m.symlinkName('notes.txt', false, ['notes.txt', 'notes link.txt']), \
          m.symlinkName('site.v2', true, ['site.v2']), \
          m.symlinkName('.profile', false, ['.profile'])]",
    ) else {
        return;
    };
    assert_eq!(
        names,
        json!([
            "notes.txt",
            "notes link.txt",
            "notes link 2.txt",
            "site.v2 link",
            ".profile link"
        ])
    );
}
