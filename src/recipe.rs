//! Replace recipes: a named list of find → replace steps, applied in order to
//! each file in one pass (the file is read once and written once), so a later
//! step sees what an earlier one made.
//!
//! A step's find is one literal string (or one regex) — not split into terms
//! the way the search box splits its query — with match case and whole word
//! as asked. Its replacement is a template ([`crate::replace::Template`]) in
//! regex steps and literal otherwise.

use anyhow::{anyhow, Result};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use crate::replace::{replace_all, Template};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    pub find: String,
    pub replace: String,
    pub regex: bool,
    pub match_case: bool,
    pub whole_word: bool,
}

/// A step ready to run.
pub struct Compiled {
    re: Regex,
    tpl: Template,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Compile every step (an empty or broken one is an error naming the step).
pub fn compile(steps: &[Step]) -> Result<Vec<Compiled>> {
    if steps.is_empty() {
        return Err(anyhow!("The recipe has no steps"));
    }
    steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if s.find.is_empty() {
                return Err(anyhow!("Step {}: nothing to find", i + 1));
            }
            let mut pattern = if s.regex { s.find.clone() } else { regex::escape(&s.find) };
            if s.whole_word {
                let starts = s.regex || s.find.chars().next().is_some_and(is_word_char);
                let ends = s.regex || s.find.chars().last().is_some_and(is_word_char);
                if starts {
                    pattern = format!(r"\b(?:{pattern})");
                }
                if ends {
                    pattern = format!(r"(?:{pattern})\b");
                }
            }
            let re = RegexBuilder::new(&pattern)
                .case_insensitive(!s.match_case)
                .multi_line(true)
                .size_limit(1 << 20)
                .build()
                .map_err(|e| anyhow!("Step {}: {e}", i + 1))?;
            Ok(Compiled { re, tpl: Template::parse(&s.replace, s.regex) })
        })
        .collect()
}

/// Whether any step would find something in `text` (to pick the files to read).
pub fn touches(text: &str, steps: &[Compiled]) -> bool {
    steps.iter().any(|s| s.re.find_iter(text).any(|m| !m.is_empty()))
}

/// Run the steps over `text`, in order. Returns the new text and how many
/// replacements each step made.
pub fn apply(text: &str, steps: &[Compiled]) -> (String, Vec<usize>) {
    let mut cur = text.to_string();
    let mut counts = Vec::with_capacity(steps.len());
    for s in steps {
        let (next, n) = replace_all(&cur, &s.re, &s.tpl, false);
        counts.push(n);
        if n > 0 {
            cur = next;
        }
    }
    (cur, counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(find: &str, replace: &str) -> Step {
        Step { find: find.into(), replace: replace.into(), ..Default::default() }
    }

    #[test]
    fn steps_run_in_order_each_seeing_the_last() {
        let steps = compile(&[
            step("colour", "color"),
            Step { find: r"(\d+)ms".into(), replace: "$1 ms".into(), regex: true, ..Default::default() },
            Step { find: "color".into(), replace: "Color".into(), match_case: true, whole_word: true, ..Default::default() },
        ])
        .unwrap();
        let (out, counts) = apply("Colour: colour; colours, 30ms", &steps);
        // Step 1 lowercases every "colour"; step 3 then capitalises the whole words.
        assert_eq!(out, "Color: Color; colors, 30 ms");
        assert_eq!(counts, vec![3, 1, 2]);
        assert!(touches("30ms", &steps) && !touches("nothing", &steps));
    }

    #[test]
    fn a_literal_step_is_one_string_not_terms() {
        let steps = compile(&[step("a.b c", "x")]).unwrap();
        assert_eq!(apply("a.b c and aXb c", &steps).0, "x and aXb c");
    }

    #[test]
    fn bad_steps_are_named() {
        assert!(compile(&[]).is_err());
        let e = compile(&[step("ok", "x"), Step { find: "(".into(), regex: true, ..Default::default() }]).err().unwrap();
        assert!(e.to_string().starts_with("Step 2"));
        assert!(compile(&[step("", "x")]).is_err());
    }
}
