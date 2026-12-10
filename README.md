# Andurnsprāk translator

Translates English into Modern Andouran (Andurnsprāk), the language of Andour, as spoken in the Napoleonic era. It also reads Andouran back into English.

It runs in the browser as WebAssembly, and as a command-line tool for maintaining the language.

```
$ andur "Today the fleet sails to the coast."
Hūt sigelt de flōt tō de kūste.

  sigelt (sails, generated) Generated from Proto-Germanic *siglijaną. Not canon.
  flōt (fleet, proposed) Proposed word, not canon yet.
  kūste (coast, loan) German loan from Küste. Not canon.
```

## How it translates

The Andurnsprāk reference doc is canon. The translator follows its grammar:

- `-t` for he/she/it (*hi sēt*), `-en` for plurals (*wī sēen*, *hūsen*)
- `ge-` for the past (*ik gesē*, *ik habē gesēn*)
- `nē` before the verb (*ik nē gān*)
- English *do* and *-ing* forms disappear (*What are you doing?* → *Wat makē dū?*)
- verb-second word order: *Today I see the stone* → *Hūt sē ik de stēn*
- feminine titles: *the earl* → *eirl/eirlja* (English doesn't say which), *the female earl* or *she is an earl* → *eirlja*, *he is an earl* → *eirl*. Only titles with a `feminine` form in the lexicon do this; military ranks never change

When a word isn't in the dictionary, it tries these in order and stops at the first that works:

1. **Built from known words**: compounds, `-ja` feminines (*hertugja*), `-sdōmet` realms, `-er` agents
2. **Proto-Germanic root** run through the doc's sound changes (*\*wulfaz* → *wulf*)
3. **German loan** with Andouran spelling (*Muskete* → *muskete*), following the doc's rule for Napoleonic-era words
4. **Nothing found**: the word stays in `[brackets]` so the gap is visible. A capitalised word in the middle of a sentence is kept as it is instead, on the guess that it's a name, and flagged as *name?*

Anything that isn't canon gets flagged: underlined on the website, coloured in the terminal.

## The data files

All of the language lives in `data/`. Edit these, not the Rust code.

| File | What's in it |
|---|---|
| `lexicon.toml` | The dictionary. `source = "doc"` (canon), `"promoted"` (approved later) or `"proposed"` (suggestion, flagged) |
| `grammar.toml` | Endings, articles, pronouns, "to be", and the **rulings** list of provisional rules |
| `roots.toml` | Proto-Germanic roots for generating new words |
| `loans.toml` | German source words for Napoleonic-era terms |
| `english.toml` | Irregular English forms (saw → see). Rarely needs touching |

Spelling variants are welcome: `variants = ["dag", "dagh"]`. The gloss mode understands all of them, with or without macrons.

## Provisional rules

The doc doesn't settle everything. Each open question is a `[rulings.*]` entry in `grammar.toml` with `status = "provisional"`, and every word decided by one is flagged with the explanation. When the head of development decides, change the rule and set `status = "canon"`, and the flag goes away.

Open right now:

- **second-singular**: *Dū sē* (doc table) or *Dū makst* (doc examples)?
- **be-paradigm**: *ik bē* and plural *bēn* are guesses; only *is* and *bist* are in the doc
- **be-past**: past of "to be" (using *gebē*)
- **neuter-article**: *det* for "the" before neuter nouns, or *dat*, or always *de*?
- **object-pronouns**: me/him/her/them reuse the subject form (only *uns* is in the doc)
- **you-number**: English "you" is treated as singular *dū*
- **possessives**: his/her/its/our/their aren't in the doc
- **future**: "will" is translated with *wiljē* (want)
- **passive**: *bē* + participle
- **word-order-subclause**: subordinate clauses keep English order
- **feminine plurals**: *eirlja* → *eirljan* (nouns ending in -a take -n; the doc has no -ja plurals)

Not a ruling, but worth knowing: the doc's grammar section says adjectives never change, so the translator writes *en grōt schip*, while one doc example has *grōten schip*.

## Command line

Install from the repo folder (needs [Rust](https://rustup.rs)):

```bash
cargo install --path crates/andur-cli
```

```bash
andur "I see the stone."            # translate
andur gloss "Ik sē de stēn."        # Andouran → English, word by word
andur word wolf                     # show how a word is built, step by step
andur check                         # check the data files + the doc's example sentences
andur --no-macrons "I see the stone."
echo "I see the stone." | andur     # reads stdin too, handy for rofi
```

`andur` reads the `data/` folder of the clone you installed it from, wherever you run it, so dictionary edits show up immediately without rebuilding. (If you move the clone, reinstall, or set `ANDUR_DATA` to its `data/` folder.)

## Suggesting and promoting words

**Anyone** can click a flagged word on the website and press **Suggest on GitHub**, which opens a pre-filled issue, or **Copy suggestion** to paste it on Discord.

**Maintainers** promote approved words on their own machine:

```bash
andur promote musket                # accept the generated form
andur promote cannon kanōne         # or give your own spelling
git commit -am "Promote musket and cannon"
git push
```

`promote` either adds a new entry to `lexicon.toml` (`source = "promoted"`, with the date) or flips a proposed entry to promoted. It refuses to write anything that would break the file. After the push, GitHub Actions runs the tests and redeploys the site within a few minutes.

## Website

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.100
./build-web.sh
python3 -m http.server -d web 8000
```

Then open http://localhost:8000.

The theme takes oxblood and gold from the church art and red, blue and gold from the flag. Every colour is a variable at the top of `web/style.css`. The fonts are bundled in `web/fonts/` (Grenze Gotisch, Playfair Display SC and EB Garamond, all under the SIL Open Font License), so the site loads nothing from outside. The ornaments in `web/img/` are the Andouran Discord's public artwork.

**One-time GitHub setup:** repo **Settings → Pages → Source: GitHub Actions**. The site then lives at `https://parrotsaregreat.github.io/andurnsprak/`.

## Layout

```
data/               the language (edit these)
crates/andur-core   translation engine
crates/andur-cli    the `andur` command
crates/andur-web    WebAssembly bindings
web/                the website (fonts/ and img/ hold the theme's fonts and artwork)
```
