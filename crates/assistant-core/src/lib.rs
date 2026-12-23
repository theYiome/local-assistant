//! Portable routing, recipe validation, and durable learning. No OS or UI APIs.
pub mod speech;
pub mod voice;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::Write, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Application {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Capability {
    pub id: String,
    pub availability: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "tool", deny_unknown_fields)]
pub enum Action {
    #[serde(rename = "tool.invoke")]
    Tool {
        tool_id: String,
        arguments: serde_json::Value,
    },
    #[serde(rename = "app.open")]
    OpenApp { app_id: String },
    #[serde(rename = "app.quit")]
    QuitApp { app_id: String },
    #[serde(rename = "audio.volume.set")]
    SetVolume { percent: u8 },
    #[serde(rename = "display.brightness.set")]
    SetBrightness { percent: u8 },
    #[serde(rename = "desktop.reveal")]
    ShowDesktop,
    #[serde(rename = "window.close")]
    CloseWindow,
    #[serde(rename = "window.minimize")]
    MinimizeWindow,
    #[serde(rename = "system.info")]
    SystemInfo,
}

impl Action {
    pub fn tool(&self) -> &str {
        match self {
            Self::Tool { tool_id, .. } => tool_id,
            Self::OpenApp { .. } => "app.open",
            Self::QuitApp { .. } => "app.quit",
            Self::SetVolume { .. } => "audio.volume.set",
            Self::SetBrightness { .. } => "display.brightness.set",
            Self::ShowDesktop => "desktop.reveal",
            Self::CloseWindow => "window.close",
            Self::MinimizeWindow => "window.minimize",
            Self::SystemInfo => "system.info",
        }
    }

    pub fn validate(&self, apps: &[Application], caps: &[Capability]) -> Result<(), String> {
        if !caps
            .iter()
            .any(|c| c.id == self.tool() && c.availability == "available")
        {
            return Err(format!(
                "{} is not currently available. Check capabilities and permissions.",
                self.tool()
            ));
        }
        match self {
            Self::Tool { tool_id, arguments } => assistant_tools::validate(tool_id, arguments)?,
            Self::OpenApp { app_id } | Self::QuitApp { app_id } => {
                if !apps.iter().any(|a| &a.id == app_id) {
                    return Err(format!(
                        "Application {app_id} was not found. Refresh discovery."
                    ));
                }
            }
            Self::SetVolume { percent } | Self::SetBrightness { percent } if *percent > 100 => {
                return Err("Percentage must be between 0 and 100.".into());
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub title: String,
    pub steps: Vec<Action>,
}

impl Plan {
    pub fn validate(&self, apps: &[Application], caps: &[Capability]) -> Result<(), String> {
        if self.title.trim().is_empty() || self.title.len() > 200 {
            return Err("A plan needs a short title.".into());
        }
        if self.steps.is_empty() || self.steps.len() > 6 {
            return Err("A recipe must contain between one and six actions.".into());
        }
        for step in &self.steps {
            step.validate(apps, caps)?;
        }
        Ok(())
    }

    pub fn learnable(&self) -> bool {
        // Foreground-relative actions depend on ephemeral UI state. Don't cache them.
        !self.steps.iter().any(|a| {
            if let Action::Tool { tool_id, .. } = a {
                return assistant_tools::find(tool_id).is_none_or(|s| !s.learnable);
            }
            matches!(
                a,
                Action::CloseWindow | Action::MinimizeWindow | Action::ShowDesktop
            )
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recipe {
    pub id: String,
    pub phrase: String,
    pub plan: Plan,
    pub platform: String,
    pub source: String,
    pub created_at: u64,
    pub uses: u64,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub phrase: String,
    pub route: String,
    pub success: bool,
    pub detail: String,
    pub elapsed_ms: u64,
    pub at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub version: u32,
    pub recipes: Vec<Recipe>,
    pub runs: Vec<Run>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            version: 1,
            recipes: vec![],
            runs: vec![],
        }
    }
}

impl Memory {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => {
                let m: Self = serde_json::from_slice(&bytes).map_err(|e| {
                    format!("Memory is invalid; the original file was preserved: {e}")
                })?;
                if m.version != 1 {
                    return Err("Unsupported memory version; original file preserved.".into());
                }
                Ok(m)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Cannot read memory: {e}")),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let parent = path.parent().ok_or("Memory needs a parent directory")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        tmp.write_all(&serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remember(&mut self, mut recipe: Recipe) -> Result<(), String> {
        recipe.phrase = normalize(&recipe.phrase);
        if recipe.phrase.is_empty() || recipe.phrase.len() > 300 {
            return Err("Choose a phrase between 1 and 300 characters.".into());
        }
        if has_negation(&recipe.phrase) {
            return Err("Choose an affirmative phrase for an automatic routine.".into());
        }
        if !recipe.plan.learnable() {
            return Err("Window-relative actions and desktop toggles cannot become automatic recipes in this prototype.".into());
        }
        if self
            .recipes
            .iter()
            .any(|r| r.platform == recipe.platform && normalize(&r.phrase) == recipe.phrase)
        {
            return Err("That phrase already has a recipe. Remove it before replacing it.".into());
        }
        if self.recipes.len() >= 100 {
            return Err("Prototype memory is limited to 100 recipes.".into());
        }
        self.recipes.push(recipe);
        Ok(())
    }

    pub fn learn_completed(&mut self, recipe: Recipe, outcomes: &[bool]) -> Result<(), String> {
        if outcomes.is_empty()
            || outcomes.len() != recipe.plan.steps.len()
            || !outcomes.iter().all(|done| *done)
        {
            return Err("Only a fully completed routine can be learned.".into());
        }
        self.remember(recipe)
    }

    pub fn record(&mut self, run: Run) {
        self.runs.insert(0, run);
        self.runs.truncate(100);
    }

    pub fn recall(&self, query: &str, platform: &str) -> Vec<Recipe> {
        // Tiny local retrieval: lexical matches provide context, never auto-execution.
        let words: HashSet<_> = normalize(query)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut scored: Vec<_> = self
            .recipes
            .iter()
            .filter(|r| r.platform == platform && r.enabled)
            .map(|r| {
                let n = normalize(&r.phrase);
                let score = n.split_whitespace().filter(|w| words.contains(*w)).count();
                (score, r)
            })
            .filter(|(score, _)| *score > 0)
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.phrase.cmp(&b.1.phrase)));
        scored.into_iter().take(3).map(|(_, r)| r.clone()).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Route {
    Builtin { plan: Plan },
    Learned { recipe_id: String, plan: Plan },
    NeedsPlanner { reason: String },
}

pub fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '%' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn route(text: &str, memory: &Memory, apps: &[Application], platform: &str) -> Route {
    let n = normalize(text);
    if n.is_empty() || text.len() > 1000 {
        return Route::NeedsPlanner {
            reason: "Enter a short instruction.".into(),
        };
    }
    if has_negation(&n) || has_negative_number(text) {
        return Route::NeedsPlanner {
            reason: "This request needs interpretation; it won't run as a simple command.".into(),
        };
    }
    // Builtins win; a learned phrase cannot override ordinary system controls.
    let action = if n == "show desktop" || n == "show the desktop" {
        Some(Action::ShowDesktop)
    } else if n == "close window" || n == "close this window" {
        Some(Action::CloseWindow)
    } else if n == "minimize window" || n == "minimize this window" {
        Some(Action::MinimizeWindow)
    } else if n == "system info" || n == "system status" {
        Some(Action::SystemInfo)
    } else if let Some(percent) = percentage(&n, "volume") {
        Some(Action::SetVolume { percent })
    } else if let Some(percent) = percentage(&n, "brightness") {
        Some(Action::SetBrightness { percent })
    } else {
        let request = n
            .strip_prefix("open ")
            .map(|s| (s, false))
            .or_else(|| n.strip_prefix("launch ").map(|s| (s, false)))
            .or_else(|| n.strip_prefix("quit ").map(|s| (s, true)));
        request.and_then(|(name, quit)| {
            let found: Vec<_> = apps
                .iter()
                .filter(|a| normalize(&a.name) == name || normalize(&a.id) == name)
                .collect();
            if found.len() != 1 {
                return None;
            }
            Some(if quit {
                Action::QuitApp {
                    app_id: found[0].id.clone(),
                }
            } else {
                Action::OpenApp {
                    app_id: found[0].id.clone(),
                }
            })
        })
    };
    if let Some(action) = action {
        return Route::Builtin {
            plan: Plan {
                title: text.trim().into(),
                steps: vec![action],
            },
        };
    }
    if let Some(r) = memory
        .recipes
        .iter()
        .find(|r| r.enabled && r.platform == platform && normalize(&r.phrase) == n)
    {
        return Route::Learned {
            recipe_id: r.id.clone(),
            plan: r.plan.clone(),
        };
    }
    Route::NeedsPlanner {
        reason: "No exact local command. Ask the planner or teach a reusable recipe.".into(),
    }
}

/// Conservative English negation check over normalized command text.
pub fn has_negation(text: &str) -> bool {
    text.split_whitespace()
        .any(|w| ["no", "not", "don", "dont", "never", "except", "unless"].contains(&w))
}

/// Do not let punctuation normalization turn a negative setting into a positive one.
pub fn has_negative_number(text: &str) -> bool {
    text.char_indices().any(|(i, c)| {
        matches!(c, '-' | '−')
            && text[i + c.len_utf8()..]
                .trim_start()
                .starts_with(|next: char| next.is_ascii_digit())
    })
}

fn percentage(text: &str, subject: &str) -> Option<u8> {
    let rest = text
        .strip_prefix(&format!("set {subject} to "))
        .or_else(|| text.strip_prefix(&format!("{subject} ")))?;
    let number = rest
        .strip_suffix(" percent")
        .or_else(|| rest.strip_suffix('%'))
        .unwrap_or(rest)
        .trim();
    if !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let value: u8 = number.parse().ok()?;
    (value <= 100).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apps() -> Vec<Application> {
        vec![Application {
            id: "com.apple.Safari".into(),
            name: "Safari".into(),
            path: "/Applications/Safari.app".into(),
        }]
    }
    fn caps() -> Vec<Capability> {
        [
            "app.open",
            "app.quit",
            "audio.volume.set",
            "display.brightness.set",
            "desktop.reveal",
            "window.close",
            "system.info",
        ]
        .iter()
        .map(|s| Capability {
            id: (*s).into(),
            availability: "available".into(),
            reason: "".into(),
        })
        .collect()
    }
    fn recipe() -> Recipe {
        Recipe {
            id: "focus".into(),
            phrase: "Focus time!".into(),
            plan: Plan {
                title: "Focus".into(),
                steps: vec![
                    Action::OpenApp {
                        app_id: "com.apple.Safari".into(),
                    },
                    Action::SetVolume { percent: 20 },
                ],
            },
            platform: "macos".into(),
            source: "manual".into(),
            created_at: 1,
            uses: 0,
            enabled: true,
        }
    }
    #[test]
    fn direct_percent_commands() {
        for s in ["volume 30", "set volume to 30 percent", "Volume 30%"] {
            assert!(
                matches!(route(s, &Memory::default(), &apps(), "macos"), Route::Builtin { plan } if plan.steps == vec![Action::SetVolume { percent: 30 }])
            );
        }
    }
    #[test]
    fn never_dispatch_partial_negated_or_compound_requests() {
        for s in [
            "do not open Safari",
            "don't quit Safari",
            "open Safari and quit it",
            "volume 999",
            "volume -10",
            "set brightness to − 20%",
            "volume 30 and brightness 50",
            "open Safari please except tomorrow",
        ] {
            assert!(
                matches!(
                    route(s, &Memory::default(), &apps(), "macos"),
                    Route::NeedsPlanner { .. }
                ),
                "{s}"
            );
        }
    }
    #[test]
    fn app_matching_is_exact_and_unambiguous() {
        assert!(matches!(
            route("open Safari", &Memory::default(), &apps(), "macos"),
            Route::Builtin { .. }
        ));
        assert!(matches!(
            route("open Saf", &Memory::default(), &apps(), "macos"),
            Route::NeedsPlanner { .. }
        ));
        let mut duplicate = apps();
        duplicate.push(Application {
            id: "other".into(),
            ..apps()[0].clone()
        });
        assert!(matches!(
            route("open Safari", &Memory::default(), &duplicate, "macos"),
            Route::NeedsPlanner { .. }
        ));
    }
    #[test]
    fn learned_recipe_survives_restart_and_skips_planner() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("memory.json");
        let mut m = Memory::default();
        m.remember(recipe()).unwrap();
        m.save(&path).unwrap();
        let loaded = Memory::load(&path).unwrap();
        assert!(
            matches!(route("FOCUS time", &loaded, &apps(), "macos"), Route::Learned { recipe_id, .. } if recipe_id == "focus")
        );
    }
    #[test]
    fn no_fuzzy_or_cross_platform_automatic_replay() {
        let mut m = Memory::default();
        m.remember(recipe()).unwrap();
        assert!(matches!(
            route("focus", &m, &apps(), "macos"),
            Route::NeedsPlanner { .. }
        ));
        assert!(matches!(
            route("focus time", &m, &apps(), "windows"),
            Route::NeedsPlanner { .. }
        ));
        assert_eq!(m.recall("focus please", "macos").len(), 1);
    }
    #[test]
    fn disabled_recipes_do_not_run() {
        let mut m = Memory::default();
        let mut r = recipe();
        r.enabled = false;
        m.remember(r).unwrap();
        assert!(matches!(
            route("focus time", &m, &apps(), "macos"),
            Route::NeedsPlanner { .. }
        ));
    }
    #[test]
    fn plan_validation_rechecks_apps_capabilities_and_bounds() {
        assert!(recipe().plan.validate(&apps(), &caps()).is_ok());
        assert!(recipe().plan.validate(&[], &caps()).is_err());
        assert!(recipe().plan.validate(&apps(), &[]).is_err());
        let mut p = recipe().plan;
        p.steps = vec![Action::SetVolume { percent: 101 }];
        assert!(p.validate(&apps(), &caps()).is_err());
        p.steps = vec![];
        assert!(p.validate(&apps(), &caps()).is_err());
    }
    #[test]
    fn unknown_tools_and_extra_arguments_are_rejected() {
        assert!(
            serde_json::from_str::<Action>(r#"{"tool":"shell.run","command":"anything"}"#).is_err()
        );
        assert!(serde_json::from_str::<Action>(
            r#"{"tool":"app.open","app_id":"x","shell":"anything"}"#
        )
        .is_err());
    }
    #[test]
    fn ephemeral_actions_are_not_learned() {
        let mut r = recipe();
        r.plan.steps = vec![Action::CloseWindow];
        assert!(Memory::default().remember(r).is_err());
    }
    #[test]
    fn corrupt_memory_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("memory.json");
        fs::write(&path, "broken").unwrap();
        assert!(Memory::load(&path).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "broken");
    }
    #[test]
    fn duplicate_recipe_requires_explicit_replacement() {
        let mut m = Memory::default();
        m.remember(recipe()).unwrap();
        assert!(m.remember(recipe()).is_err());
    }
    #[test]
    fn history_is_bounded() {
        let mut m = Memory::default();
        for i in 0..120 {
            m.record(Run {
                id: i.to_string(),
                phrase: "x".into(),
                route: "builtin".into(),
                success: true,
                detail: "ok".into(),
                elapsed_ms: 1,
                at: 1,
            });
        }
        assert_eq!(m.runs.len(), 100);
        assert_eq!(m.runs[0].id, "119");
    }
    #[test]
    fn only_complete_successful_execution_is_promoted() {
        for outcomes in [vec![], vec![true], vec![true, false], vec![false, true]] {
            let mut m = Memory::default();
            assert!(m.learn_completed(recipe(), &outcomes).is_err());
            assert!(m.recipes.is_empty());
        }
        let mut m = Memory::default();
        m.learn_completed(recipe(), &[true, true]).unwrap();
        assert_eq!(m.recipes.len(), 1);
    }
    #[test]
    fn reviewed_compound_phrases_replay_but_negated_phrases_cannot_be_learned() {
        let mut m = Memory::default();
        let mut r = recipe();
        r.phrase = "open my browser and focus".into();
        m.remember(r).unwrap();
        assert!(matches!(
            route("open my browser and focus", &m, &apps(), "macos"),
            Route::Learned { .. }
        ));
        let mut r = recipe();
        r.phrase = "do not focus".into();
        assert!(m.remember(r).is_err());
    }
}

#[cfg(test)]
mod daily_recipe_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn learned_relative_adjustment_keeps_its_delta_and_never_promotes_reads() {
        let plan = Plan {
            title: "Softer".into(),
            steps: vec![Action::Tool {
                tool_id: "audio.volume.adjust".into(),
                arguments: json!({"delta_points":-10}),
            }],
        };
        assert!(plan.learnable());
        let mut memory = Memory::default();
        memory
            .learn_completed(
                Recipe {
                    id: "soft".into(),
                    phrase: "a little softer".into(),
                    plan: plan.clone(),
                    platform: "macos".into(),
                    source: "local_model".into(),
                    created_at: 1,
                    uses: 0,
                    enabled: true,
                },
                &[true],
            )
            .unwrap();
        assert!(
            matches!(route("a little softer",&memory,&[],"macos"),Route::Learned{plan:p,..} if p==plan)
        );
        let read = Plan {
            title: "Read".into(),
            steps: vec![Action::Tool {
                tool_id: "audio.volume.get".into(),
                arguments: json!({}),
            }],
        };
        assert!(!read.learnable());
    }
}
