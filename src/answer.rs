//! The JSON answer contract.

use crate::error::CalqError;
use serde::Serialize;

#[derive(Debug, Clone, Default)]
pub struct Notes {
    pub trace: Vec<String>,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
    pub sources: Vec<String>,
}

fn push_unique(list: &mut Vec<String>, s: String) {
    if !list.contains(&s) {
        list.push(s);
    }
}

impl Notes {
    pub fn trace(&mut self, s: impl Into<String>) {
        push_unique(&mut self.trace, s.into());
    }
    pub fn assume(&mut self, s: impl Into<String>) {
        push_unique(&mut self.assumptions, s.into());
    }
    pub fn warn(&mut self, s: impl Into<String>) {
        push_unique(&mut self.warnings, s.into());
    }
    pub fn source(&mut self, s: impl Into<String>) {
        push_unique(&mut self.sources, s.into());
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OkAnswer {
    pub ok: bool,
    pub value: String,
    pub text: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub trace: Vec<String>,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrAnswer {
    pub ok: bool,
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Answer {
    Ok(OkAnswer),
    Err(ErrAnswer),
}

impl Answer {
    pub fn ok(value: String, text: String, kind: &'static str, notes: Notes) -> Self {
        Answer::Ok(OkAnswer {
            ok: true,
            value,
            text,
            kind,
            trace: notes.trace,
            assumptions: notes.assumptions,
            warnings: notes.warnings,
            sources: notes.sources,
        })
    }

    pub fn err(e: CalqError) -> Self {
        Answer::Err(ErrAnswer {
            ok: false,
            error: e.message,
            hint: e.hint,
            suggestions: e.suggestions,
        })
    }

    pub fn is_ok(&self) -> bool {
        matches!(self, Answer::Ok(_))
    }

    /// One human-readable line, used by `--text`.
    pub fn text_line(&self) -> String {
        match self {
            Answer::Ok(a) => {
                let mut s = a.text.clone();
                for w in &a.warnings {
                    s.push_str(&format!("  (warning: {w})"));
                }
                s
            }
            Answer::Err(e) => {
                let mut s = format!("error: {}", e.error);
                if let Some(h) = &e.hint {
                    s.push_str(&format!(" (hint: {h})"));
                }
                if !e.suggestions.is_empty() {
                    s.push_str(&format!(" (try: {})", e.suggestions.join(", ")));
                }
                s
            }
        }
    }
}
