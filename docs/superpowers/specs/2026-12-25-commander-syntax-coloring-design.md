# Commander syntax coloring

The raw view of the inspector colors the text of a file in a language it
knows. Which languages those are is chosen under Settings → Commander.

## The languages

`source/commander/web/languages.json` is the one list. Each entry has an `id`,
a `name`, the `grammar` it is read with, the `endings` and whole `names` of its
files, and `on`: whether it is colored when nobody has said anything. The
component builds the file in and the page reads it; the settings page reads
the same file from the source tree.

- **On**: Markdown, JSON, JSON Lines, HTML, XML and its many endings (SVG,
  plist, XSD, RSS …), CSS, SCSS, Less, JavaScript, TypeScript, CSV, Rust, YAML,
  TOML, diff, Python, shell, SQL, ini and the like, Makefile, Dockerfile.
- **Off**, there to be switched on: the other grammars that the vendored
  highlight.js has (C, C++, C#, Go, GraphQL, Java, Kotlin, Lua, Objective-C,
  Perl, PHP, R, Ruby, Swift, Visual Basic, WebAssembly text).

A file is told by its whole name (`Cargo.lock`), then by its ending, then by a
name in front of a dot (`Dockerfile.dev`, `.env.local`). An ending that marks a
copy is passed over (`config.yaml.example`). A file whose name says nothing is
told by its first line: `#!`, `diff --git`, `<?xml`.

Four grammars are the Commander's own: CSV gives each column a color, JSON
Lines reads each line by itself so that a broken line does not color the rest,
diff goes by the number of lines a hunk says it has, and Dockerfile is not
among the vendored grammars.

## Drawing

- The text is shown at once, plain. A worker (`commander-colors.js`) finds the
  colors, and the page puts them in when they come. The page never waits: a
  file that takes the worker longer than three seconds stays plain, the worker is
  ended, and the foot says so.
- The colors change no letter's place: no bold and no italics. The edit view
  lays its text out as raw does, so a line keeps its place between the two.
- A file is read in parts. The worker keeps the text it has had, so a comment
  that began in one part goes on in the next. The first 1 MiB is colored.
- One set of colors, for raw and for the code in formatted markdown, each with
  a light and a dark value. It takes the place of the vendored style sheet,
  which has only light ones.
- Edit, follow and hex stay plain.

## The setting

`commander.languages` holds only what differs from the list, as
`{"swift": true, "less": false}`. A language that is added to the list later is
then on or off as the list says, also for someone who has changed another.

`PUT /settings/commander/api/languages/<id>` with `{"on": true}` changes one.
The Commander's page is given the choices on its element, as `data-languages`.
A page without it (the standalone one) colors the languages that are on.

Settings → Commander shows a checkbox for each language with its endings.

## Not done

Languages that the vendored library lacks, and giving an ending of one's own to
a language.
