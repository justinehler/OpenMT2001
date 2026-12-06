//! Capabilities of one supplied executable/file set. No original payload is
//! retained here: callers supply engine-owned dependency names and remedies.
use super::schema::DependencyState;
use serde::Serialize;
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum State {
    Resolved,
    Derived,
    Missing,
    Ambiguous,
    Malformed,
    /// The engine deliberately skips this on purpose; nothing is wrong and
    /// nothing is degraded. It stays in the report and the log but never
    /// raises a player notice.
    Skipped,
}
impl From<DependencyState> for State {
    fn from(value: DependencyState) -> Self {
        match value {
            DependencyState::Missing => Self::Missing,
            DependencyState::Ambiguous => Self::Ambiguous,
            DependencyState::Malformed => Self::Malformed,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Capability {
    pub feature: String,
    pub dependency: String,
    pub state: State,
    pub remedy: String,
}
impl Capability {
    pub fn degraded(&self) -> bool {
        !matches!(
            self.state,
            State::Resolved | State::Derived | State::Skipped
        )
    }
}
/// Clones share updates across the asset loader, city worker and presentation.
#[derive(Clone, Default, Debug)]
pub struct Report(Arc<Mutex<Vec<Capability>>>);
thread_local! { static CURRENT: RefCell<Report> = RefCell::new(Report::default()); }
impl Report {
    pub fn current() -> Self {
        CURRENT.with(|current| current.borrow().clone())
    }
    pub fn enter(&self) -> Scope {
        Scope(
            Some(CURRENT.with(|current| current.replace(self.clone()))),
            std::marker::PhantomData,
        )
    }
    /// Record validated adapter products without retaining their payloads.
    pub fn include_resolution(&self, resolution: &super::resolver::Resolution) {
        use super::resolver::BindingSource;
        for binding in resolution.bindings() {
            let dependency = format!("Executable schema {}", binding.schema.id.0);
            let (feature, state) = match &binding.source {
                BindingSource::Unavailable(value) => (value.feature.clone(), value.state.into()),
                BindingSource::Derived { .. } => (dependency.clone(), State::Derived),
                _ => (dependency.clone(), State::Resolved),
            };
            self.record(
                &feature,
                &dependency,
                state,
                if matches!(state, State::Resolved | State::Derived) {
                    ""
                } else {
                    "Check your game files or supply a patch."
                },
            );
        }
    }
    pub fn notices(&self) -> Vec<Capability> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|row| row.degraded())
            .cloned()
            .collect()
    }
    pub fn snapshot(&self) -> Vec<Capability> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    /// One entry per feature. Repeated reads never multiply player notices.
    /// A later failure replaces an earlier successful probe.
    pub fn record(&self, feature: &str, dependency: &str, state: State, remedy: &str) {
        self.record_new(feature, dependency, state, remedy);
    }
    /// Like [`record`](Self::record), and says whether the report changed
    /// (a new feature row, or a failure replacing an earlier success), so the
    /// caller can log the event once instead of on every repeat.
    pub fn record_new(&self, feature: &str, dependency: &str, state: State, remedy: &str) -> bool {
        let mut rows = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let row = Capability {
            feature: feature.into(),
            dependency: dependency.into(),
            state,
            remedy: remedy.into(),
        };
        if let Some(old) = rows.iter_mut().find(|old| old.feature == feature) {
            if !old.degraded() && row.degraded() {
                *old = row;
                return true;
            }
            false
        } else {
            rows.push(row);
            true
        }
    }
    /// Use a typed absence for optional data, never a fabricated zero image.
    pub fn optional<T>(
        &self,
        feature: &str,
        dependency: &str,
        state: State,
        value: Result<T, String>,
    ) -> Option<T> {
        match value {
            Ok(value) => {
                self.record(feature, dependency, State::Resolved, "");
                Some(value)
            }
            Err(_) => {
                self.record(
                    feature,
                    dependency,
                    state,
                    "Check your game files or supply a patch.",
                );
                None
            }
        }
    }
    pub fn write_json(&self, out: &mut dyn std::io::Write) -> Result<(), String> {
        serde_json::to_writer(
            &mut *out,
            &serde_json::json!({"capabilities": self.snapshot()}),
        )
        .map_err(|e| e.to_string())?;
        writeln!(out).map_err(|e| e.to_string())
    }
}
/// Thread-local routing is scoped; independent installations/tests do not share
/// notices. Workers explicitly enter the retained installation report.
/// The guard cannot cross threads because restoring another thread is invalid.
pub struct Scope(Option<Report>, std::marker::PhantomData<std::rc::Rc<()>>);
impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(previous) = self.0.take() {
            CURRENT.with(|current| {
                current.replace(previous);
            });
        }
    }
}
/// Required dependencies remain errors, with a stable engine-owned name.
pub fn required<T>(dependency: &str, result: Result<T, String>) -> Result<T, String> {
    result.map_err(|error| format!("Required city dependency '{dependency}': {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_failure_is_once_per_feature_and_scoped_to_file_set() {
        let report = Report::default();
        let _scope = report.enter();
        for _ in 0..3 {
            assert!(
                Report::current()
                    .optional::<()>(
                        "Ambient lights",
                        "locator model",
                        State::Missing,
                        Err("absent".into())
                    )
                    .is_none()
            );
        }
        assert_eq!(report.snapshot().len(), 1);
        let other = Report::default();
        {
            let _other = other.enter();
            assert!(Report::current().snapshot().is_empty());
        }
        assert_eq!(Report::current().snapshot().len(), 1);
        let worker = report.clone();
        std::thread::spawn(move || {
            let _scope = worker.enter();
            Report::current().record(
                "Ambient lights",
                "locator model",
                State::Missing,
                "Check files",
            );
        })
        .join()
        .unwrap();
        assert_eq!(report.snapshot().len(), 1);
        assert!(other.snapshot().is_empty());
    }
    #[test]
    fn required_dependency_is_named_and_optional_success_is_silent() {
        let report = Report::default();
        assert_eq!(
            report.optional("Art", "model", State::Missing, Ok(42)),
            Some(42)
        );
        assert!(report.snapshot().iter().all(|row| !row.degraded()));
        assert!(
            required::<()>("city topology", Err("ambiguous binding".into()))
                .unwrap_err()
                .contains("city topology")
        );
        let mut json = Vec::new();
        report.write_json(&mut json).unwrap();
        assert!(
            serde_json::from_slice::<serde_json::Value>(&json).unwrap()["capabilities"].is_array()
        );
    }
}

#[cfg(test)]
mod content_tests {
    use super::*;
    #[test]
    fn missing_label_uses_neutral_text_and_reaches_the_same_report_once() {
        let report = Report::default();
        let _scope = report.enter();
        let language =
            crate::packed_language::PackedLanguage::parse(&[95, 0], (0..95).collect()).unwrap();
        let first = language.row(999).unwrap();
        assert!(!first.is_empty());
        assert_eq!(first, language.row(1000).unwrap());
        let rows = report.snapshot();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].feature, "Labels");
    }
}
