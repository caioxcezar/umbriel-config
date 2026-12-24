//! What a shortcut or a screen corner does: the actions Umbriel knows, and their arguments.
//!
//! The list comes from `umbriel msg --help`, so that actions of newer versions appear by
//! themselves. An action text is only ever rewritten from a [`Call`] that was read from it in full.

/// Where `window-move-to` can place a window. The help only says `<anchor>`.
const ANCHORS: &[&str] = &[
    "top_left",
    "top",
    "top_right",
    "left",
    "center",
    "right",
    "bottom_left",
    "bottom",
    "bottom_right",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    /// The heading it stands under, in Umbriel's words.
    pub group: String,
    /// Umbriel's own description, in English.
    pub description: String,
    /// The different ways to write its arguments, at least one.
    pub forms: Vec<Vec<Part>>,
}

/// One argument.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The placeholder, flag or word from the help, without its decoration.
    pub id: String,
    /// The word before the value, such as `--output`.
    pub flag: Option<String>,
    pub optional: bool,
    pub slot: Slot,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    /// A word that is there or not.
    Word(String),
    /// Everything up to the end, exactly as written.
    Command,
    Choice(Vec<String>),
    Number {
        min: f64,
        max: f64,
        whole: bool,
    },
    /// None at all, or at least two of these in the user's order.
    Several(Vec<String>),
    Text,
}

/// An action with its arguments filled in, or not yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub action: Action,
    pub form: usize,
    /// For each part of the form: nothing when it is left out, several only for [`Slot::Several`].
    pub values: Vec<Vec<String>>,
}

/// Reads the list of actions from `umbriel msg --help`: a heading, then indented lines with the
/// usage and, at least two spaces further, the description.
pub fn parse_help(help: &str) -> Vec<Action> {
    let mut group = "";
    let mut actions = Vec::new();
    let list = help
        .lines()
        .skip_while(|line| !line.starts_with("Available actions"));
    for line in list.skip(1) {
        let Some(entry) = line.strip_prefix("  ") else {
            group = line.trim();
            continue;
        };
        let Some((usage, description)) = entry.split_once("  ") else {
            continue;
        };
        let (name, arguments) = usage.split_once(' ').unwrap_or((usage, ""));
        actions.push(Action {
            name: name.into(),
            group: group.into(),
            description: description.trim().into(),
            forms: forms(arguments),
        });
    }
    actions
}

/// Splits at a separator outside brackets.
fn split_outside(text: &str, separator: char) -> Vec<&str> {
    let (mut depth, mut start, mut pieces) = (0, 0, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '<' | '[' => depth += 1,
            '>' | ']' => depth -= 1,
            _ if c == separator && depth == 0 => {
                pieces.push(text[start..i].trim());
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    pieces.push(text[start..].trim());
    pieces.retain(|piece| !piece.is_empty());
    pieces
}

fn enclosed(text: &str, open: char, close: char) -> Option<&str> {
    text.strip_prefix(open)?.strip_suffix(close)
}

fn forms(usage: &str) -> Vec<Vec<Part>> {
    let mut all = Vec::new();
    for alternative in split_outside(usage, '|') {
        all.extend(sequence(alternative));
    }
    if all.is_empty() {
        all.push(Vec::new());
    }
    all
}

/// The forms of arguments that follow each other.
fn sequence(usage: &str) -> Vec<Vec<Part>> {
    let mut all = vec![Vec::new()];
    let mut flag: Option<&str> = None;
    for word in split_outside(usage, ' ') {
        let next: Vec<Vec<Part>> = if let Some(inner) = enclosed(word, '[', ']') {
            let mut inner = forms(inner);
            if let [only] = &mut inner[..]
                && let [part] = &mut only[..]
            {
                part.optional = true;
                inner
            } else {
                inner.insert(0, Vec::new());
                inner
            }
        } else if let Some(inner) = enclosed(word, '<', '>') {
            let flag = flag.take();
            let part = |id: &str, slot| Part {
                id: flag.unwrap_or(id).trim_start_matches('-').into(),
                flag: flag.map(str::to_owned),
                optional: false,
                slot,
            };
            placeholder(inner, part)
        } else if word.starts_with("--") && usage.contains(&format!("{word} <")) {
            flag = Some(word);
            continue;
        } else {
            vec![vec![Part {
                id: word.trim_start_matches('-').into(),
                flag: None,
                optional: false,
                slot: Slot::Word(word.into()),
            }]]
        };
        all = all
            .iter()
            .flat_map(|before| {
                next.iter()
                    .map(|after| before.iter().chain(after).cloned().collect())
            })
            .collect();
    }
    all
}

fn placeholder(inner: &str, part: impl Fn(&str, Slot) -> Part) -> Vec<Vec<Part>> {
    let number = |min, max, whole| Slot::Number { min, max, whole };
    let options = split_outside(inner, '|');
    if options.len() > 1 {
        let strings = |values: &[&str]| values.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>();
        // `a|b|toggle [mode1 mode2 ...]`
        if let Some((word, _)) = options[options.len() - 1].split_once(" [") {
            let plain = strings(&options[..options.len() - 1]);
            return vec![
                vec![part("choice", Slot::Choice(plain.clone()))],
                vec![
                    part(word, Slot::Word(word.into())),
                    Part {
                        optional: true,
                        ..part("several", Slot::Several(plain))
                    },
                ],
            ];
        }
        return vec![vec![part("choice", Slot::Choice(strings(&options)))]];
    }
    let range = inner
        .split_once('-')
        .and_then(|(min, max)| Some((min.parse().ok()?, max.parse().ok()?)));
    let limit = f64::from(i32::MAX);
    // Limits the help leaves out are from https://docs.noctalia.dev/umbriel/actions/.
    let slot = match (inner, range) {
        (_, Some((min, max))) => number(min, max, true),
        ("cmd...", _) => Slot::Command,
        ("anchor", _) => Slot::Choice(ANCHORS.iter().map(|v| (*v).to_owned()).collect()),
        ("index", _) => number(1.0, limit, true),
        ("delta", _) => number(-0.9, 0.9, false),
        ("fraction", _) => number(0.1, 4.0, false),
        ("nits", _) => number(80.0, 1000.0, false),
        ("x" | "y" | "delta-x" | "delta-y", _) => number(-limit, limit, true),
        _ => Slot::Text,
    };
    vec![vec![part(inner.trim_end_matches("..."), slot)]]
}

impl Action {
    /// Umbriel needs some arguments only in certain configurations, which its help cannot tell.
    pub fn require(&mut self, id: &str) {
        let parts = self.forms.iter_mut().flatten();
        for part in parts.filter(|part| part.id == id) {
            part.optional = false;
        }
    }
}

impl Part {
    /// Whether Umbriel would take this value here, as far as that can be told without it.
    pub fn accepts(&self, value: &str) -> bool {
        match &self.slot {
            Slot::Word(word) => value == word,
            Slot::Command => !value.trim().is_empty(),
            Slot::Choice(values) | Slot::Several(values) => values.iter().any(|v| v == value),
            Slot::Number { min, max, whole } => {
                let number = if *whole {
                    value.parse::<i64>().ok().map(|n| n as f64)
                } else {
                    value.parse::<f64>().ok()
                };
                // A change of size by nothing is refused.
                number
                    .is_some_and(|n| (*min..=*max).contains(&n) && (self.id != "delta" || n != 0.0))
            }
            // Even in quotes, Umbriel takes this for a flag.
            Slot::Text => !value.is_empty() && !value.starts_with("--"),
        }
    }

    fn complete(&self, values: &[String]) -> bool {
        match (&self.slot, values) {
            (_, []) => self.optional,
            (Slot::Several(_), [_]) => false,
            (Slot::Several(_), many) => {
                let repeated = |(i, value): (usize, &String)| many[..i].contains(value);
                many.iter().all(|v| self.accepts(v)) && !many.iter().enumerate().any(repeated)
            }
            (_, [value]) => self.accepts(value),
            _ => false,
        }
    }

    /// What to begin with. Empty where only the user can tell.
    fn start(&self) -> Vec<String> {
        if self.optional {
            return Vec::new();
        }
        let value = match &self.slot {
            Slot::Word(word) => word.clone(),
            Slot::Choice(values) => values.first().cloned().unwrap_or_default(),
            Slot::Number { min, max, .. } => {
                let wanted: f64 = match self.id.as_str() {
                    "delta" => 0.1,
                    "fraction" => 0.5,
                    // The usual brightness of white in daylight.
                    "nits" => 200.0,
                    "index" => 1.0,
                    _ => 0.0,
                };
                wanted.clamp(*min, *max).to_string()
            }
            Slot::Command | Slot::Several(_) | Slot::Text => return Vec::new(),
        };
        vec![value]
    }
}

impl Call {
    pub fn new(action: Action) -> Self {
        let values = action.forms[0].iter().map(Part::start).collect();
        Self {
            action,
            form: 0,
            values,
        }
    }

    /// Reads an action text. `None` when the action or its arguments are not known in full.
    pub fn parse(text: &str, actions: &[Action]) -> Option<Self> {
        let text = text.trim();
        let (name, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let action = actions.iter().find(|a| a.name == name)?;
        let words = split(rest);
        action.forms.iter().enumerate().find_map(|(form, parts)| {
            let values = if let [part] = &parts[..]
                && part.slot == Slot::Command
            {
                vec![vec![rest.trim().to_owned()]]
            } else {
                fill(parts, words.as_ref()?)?
            };
            let call = Self {
                action: action.clone(),
                form,
                values,
            };
            call.is_complete().then_some(call)
        })
    }

    pub fn parts(&self) -> &[Part] {
        &self.action.forms[self.form]
    }

    /// Changes to another way of writing the arguments, keeping those both have.
    pub fn choose_form(&mut self, form: usize) {
        let old: Vec<_> = self.parts().iter().map(|p| p.id.clone()).collect();
        let values = self.action.forms[form].iter().map(|part| {
            let kept = old.iter().position(|id| *id == part.id);
            kept.map_or_else(|| part.start(), |i| self.values[i].clone())
        });
        self.values = values.collect();
        self.form = form;
    }

    pub fn is_complete(&self) -> bool {
        let mut parts = self.parts().iter().zip(&self.values);
        parts.all(|(part, values)| part.complete(values))
    }

    /// The action text, or `None` while something is missing.
    pub fn text(&self) -> Option<String> {
        if !self.is_complete() {
            return None;
        }
        let mut words = vec![self.action.name.clone()];
        for (part, values) in self.parts().iter().zip(&self.values) {
            if !values.is_empty() {
                words.extend(part.flag.clone());
            }
            words.extend(values.iter().map(|value| match part.slot {
                Slot::Command => value.trim().to_owned(),
                _ => quote(value),
            }));
        }
        Some(words.join(" "))
    }
}

/// Returns the effect preset or pool name referenced by an action, if any
/// (for example `effect-border-set pulse` or `effect-border-cycle my_pool`).
/// Returns `None` for `"off"` or actions that do not name an effect.
pub fn effect_name(text: &str, actions: &[Action]) -> Option<String> {
    let call = Call::parse(text, actions)?;
    if !call.action.name.starts_with("effect-") {
        return None;
    }
    for (part, values) in call.parts().iter().zip(&call.values) {
        if matches!(part.id.as_str(), "name" | "pool")
            && let Some(name) = values.first()
            && !name.is_empty()
            && name != "off"
        {
            return Some(name.clone());
        }
    }
    None
}

/// Assigns words to parts. Flags may stand anywhere, as Umbriel allows.
fn fill(parts: &[Part], words: &[String]) -> Option<Vec<Vec<String>>> {
    let mut values = vec![Vec::new(); parts.len()];
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let is_flag = word.starts_with("--");
        let i = (0..parts.len()).find(|i| {
            let (part, empty) = (&parts[*i], values[*i].is_empty());
            match (&part.flag, &part.slot) {
                (Some(flag), _) => empty && flag == word,
                (None, Slot::Word(own)) => empty && own == word,
                (None, Slot::Several(_)) => !is_flag,
                (None, _) => empty && !is_flag,
            }
        })?;
        let value = if parts[i].flag.is_some() {
            words.next()?
        } else {
            word
        };
        values[i].push(value.clone());
    }
    Some(values)
}

/// Splits like Umbriel: at spaces, except in quotes or after a backslash. In double quotes a
/// backslash only escapes a quote or another one. `None` for a quote that is never closed.
fn split(text: &str) -> Option<Vec<String>> {
    let (mut words, mut word) = (Vec::new(), None::<String>);
    let mut chars = text.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        match quote {
            Some(end) if c == end => quote = None,
            Some('"') if c == '\\' && matches!(chars.peek(), Some('"' | '\\')) => {
                word.get_or_insert_default().extend(chars.next());
            }
            Some(_) => word.get_or_insert_default().push(c),
            None if c.is_whitespace() => words.extend(word.take()),
            None => {
                let word = word.get_or_insert_default();
                match c {
                    '\'' | '"' => quote = Some(c),
                    '\\' => word.push(chars.next()?),
                    _ => word.push(c),
                }
            }
        }
    }
    words.extend(word);
    quote.is_none().then_some(words)
}

fn quote(word: &str) -> String {
    let special = |c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '\\');
    if !word.is_empty() && !word.contains(special) {
        word.to_owned()
    } else if !word.contains('\'') {
        format!("'{word}'")
    } else {
        format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELP: &str = "Usage: umbriel msg <action> [args...]

Arguments follow the action as separate words.
Available actions, grouped as the cheatsheet groups them:

Apps
  spawn <cmd...>  Run a command

Move & size
  window-modify-width-left <delta>                        Resize
  window-move-by <delta-x> <delta-y> [--window <window-id>]  Move
  workspace-set-layout <scrolling|dwindle|toggle [mode1 mode2 ...]>  Set
  workspace-switch <name> [--create] [--pull] | --index <1-64> [--output <output>]  Switch
  workspace-return-home [<name> | --index <1-64> [--output <output>] | --all]  Return
  overview-open [spread]  Open
  dpms-off [<output>]  Power off
  new-thing <gadget>  From a newer version

These actions also complete in bash.
";

    fn call(text: &str) -> Option<Call> {
        Call::parse(text, &parse_help(HELP))
    }

    #[test]
    fn key01_help_is_read_into_actions_and_arguments() {
        let actions = parse_help(HELP);
        assert_eq!(actions.len(), 9);
        assert_eq!(actions[0].group, "Apps");
        assert_eq!(actions[1].group, "Move & size");
        assert_eq!(actions[1].description, "Resize");
        let ids = |name: &str| -> Vec<Vec<String>> {
            let action = actions.iter().find(|a| a.name == name).unwrap();
            let ids = |form: &Vec<Part>| form.iter().map(|p| p.id.clone()).collect();
            action.forms.iter().map(ids).collect()
        };
        assert_eq!(
            ids("workspace-switch"),
            [vec!["name", "create", "pull"], vec!["index", "output"]]
        );
        assert_eq!(
            ids("workspace-return-home"),
            [vec![], vec!["name"], vec!["index", "output"], vec!["all"]]
        );
        assert_eq!(
            ids("workspace-set-layout"),
            [vec!["choice"], vec!["toggle", "several"]]
        );
        assert_eq!(ids("dpms-off"), [["output"]]);
        assert!(parse_help("something else").is_empty());
    }

    #[test]
    fn key01_texts_survive_reading_and_writing() {
        for text in [
            "spawn grim -g \"$(slurp)\"  'a b'.png",
            "window-modify-width-left +0.02",
            "window-move-by -5 10 --window 7",
            "workspace-set-layout toggle",
            "workspace-set-layout toggle dwindle scrolling",
            "workspace-switch 1",
            "workspace-switch 'my web' --create --pull",
            "workspace-switch \"it's \\\"x\\\"\"",
            "workspace-switch --index 3 --output 'Acme One'",
            "workspace-return-home",
            "workspace-return-home --all",
            "overview-open spread",
            "dpms-off",
        ] {
            assert_eq!(call(text).unwrap().text().as_deref(), Some(text));
        }
        let moved = call(" workspace-switch  --create my\\ web").unwrap();
        assert_eq!(moved.text().unwrap(), "workspace-switch 'my web' --create");
    }

    #[test]
    fn key01_texts_that_do_not_fit_are_not_read() {
        for text in [
            "",
            "nonsense",
            "spawn",
            "overview-open other",
            "window-modify-width-left 0",
            "window-modify-width-left 2",
            "window-move-by 1.5 2",
            "workspace-set-layout toggle dwindle",
            "workspace-set-layout toggle dwindle dwindle",
            "workspace-switch",
            "workspace-switch my web",
            "workspace-switch 'my web",
            "workspace-switch --index 65",
            "workspace-switch --index",
            "workspace-switch 1 --create --create",
            "workspace-switch '--x'",
        ] {
            assert_eq!(call(text), None, "{text}");
        }
    }

    #[test]
    fn key01_missing_arguments_keep_a_call_incomplete() {
        let actions = parse_help(HELP);
        let start =
            |name: &str| Call::new(actions.iter().find(|a| a.name == name).unwrap().clone());
        assert_eq!(start("spawn").text(), None);
        assert_eq!(start("new-thing").text(), None);
        assert_eq!(start("dpms-off").text().unwrap(), "dpms-off");
        let mut switch = start("workspace-switch");
        assert_eq!(switch.text(), None);
        switch.choose_form(1);
        assert_eq!(switch.text().unwrap(), "workspace-switch --index 1");
        switch.values[1] = vec!["DP-1".into()];
        switch.choose_form(0);
        assert_eq!(switch.text(), None);
    }

    #[test]
    fn look01_effect_name_extracts_effect_from_actions() {
        const EFFECT_HELP: &str = "Available actions:

Effects
  effect-border-set <name> [--window <window-id>]  Set border effect
  effect-border-cycle [<pool>] [--window <window-id>]  Cycle border pool
  overview-open [spread]  Open
";
        let actions = parse_help(EFFECT_HELP);
        assert_eq!(
            effect_name("effect-border-set pulse", &actions).as_deref(),
            Some("pulse")
        );
        assert_eq!(
            effect_name("effect-border-set pulse --window 7", &actions).as_deref(),
            Some("pulse")
        );
        assert_eq!(
            effect_name("effect-border-set --window 7 pulse", &actions).as_deref(),
            Some("pulse")
        );
        assert_eq!(effect_name("effect-border-set off", &actions), None);
        assert_eq!(
            effect_name("effect-border-cycle my_borders", &actions).as_deref(),
            Some("my_borders")
        );
        assert_eq!(effect_name("effect-border-cycle", &actions), None);
        assert_eq!(effect_name("overview-open", &actions), None);
    }

    fn part_is_foreign_pool(action: &str) -> bool {
        let pooled = action.starts_with("effect-") && action.ends_with("-cycle");
        pooled && action != "effect-border-cycle"
    }

    /// Every form of every action, with only what is needed and with everything.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key01_umbriel_accepts_every_action_the_picker_can_write() {
        use crate::umbriel::{Umbriel, Validator};

        let umbriel = Umbriel::default();
        let actions = umbriel.actions().unwrap();
        assert!(actions.len() > 150, "{}", actions.len());
        // Without and with the optional arguments.
        let mut texts = [Vec::new(), Vec::new()];
        for action in &actions {
            for form in 0..action.forms.len() {
                for full in [false, true] {
                    let mut call = Call::new(action.clone());
                    call.choose_form(form);
                    for (i, part) in action.forms[form].iter().enumerate() {
                        if !call.values[i].is_empty() || (part.optional && !full) {
                            continue;
                        }
                        call.values[i] = match &part.slot {
                            Slot::Word(word) => vec![word.clone()],
                            Slot::Several(values) => values[..2].to_vec(),
                            Slot::Number { min, .. } => vec![min.to_string()],
                            Slot::Choice(values) => vec![values[0].clone()],
                            Slot::Command => vec!["foot -e \"a b\"".into()],
                            Slot::Text => vec![match part.id.as_str() {
                                "pool" => "bp".into(),
                                "scratchpad" => "it's a \"pad\"".into(),
                                "name" if action.name.starts_with("effect-") => "off".into(),
                                _ => "a b".into(),
                            }],
                        };
                    }
                    // Pools have one kind each, so this one fits only the border.
                    if full && part_is_foreign_pool(&action.name) {
                        call.values[0].clear();
                    }
                    let text = call.text().unwrap_or_else(|| panic!("{call:?}"));
                    assert_eq!(Call::parse(&text, &actions).as_ref(), Some(&call), "{text}");
                    texts[usize::from(full)].push(crate::Value::from(text));
                }
            }
        }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("config.toml");
        // Four at a time, one for each corner.
        let chunks = texts.iter().map(|t| t.chunks(4)).enumerate();
        for (full, chunk) in chunks.flat_map(|(full, all)| all.map(move |c| (full, c))) {
            let corners = ["top_left", "top_right", "bottom_left", "bottom_right"];
            let mut config = String::from(
                "[effects.preset.b]\nkind = \"border\"\nshader = \"b.glsl\"\n\
                 [effects.pool.bp]\nkind = \"border\"\nchoose = [\"b\"]\n",
            );
            // As soon as one exists, Umbriel wants its name, see `Action::require`.
            if full == 1 {
                config += "[[scratchpad]]\nname = \"it's a \\\"pad\\\"\"\n";
            }
            for (corner, action) in corners.iter().zip(chunk) {
                config += &format!("[hot_corners.{corner}]\naction = {action}\n");
            }
            std::fs::write(&root, config).unwrap();
            for diagnostic in umbriel.validate(&root).unwrap() {
                assert!(
                    !diagnostic.message.contains("hot_corners"),
                    "{}",
                    diagnostic.message
                );
            }
        }
    }
}
