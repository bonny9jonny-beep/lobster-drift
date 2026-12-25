//! Search open windows via driftwm's IPC.

use crate::driftwm;

#[derive(Debug, Clone, PartialEq)]
pub struct WindowResult {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub score: i32,
}

impl WindowResult {
    pub fn compute_score(app_id: &str, title: &str, query: &str) -> i32 {
        let app = app_id.to_lowercase();
        let t = title.to_lowercase();
        let q = query.to_lowercase();

        let mut score = 0;

        if app == q || t == q {
            score += 1000;
        } else if app.starts_with(&q) || t.starts_with(&q) {
            score += 500;
        } else if app.contains(&q) || t.contains(&q) {
            score += 200;
        }

        // Prefer focused windows.
        score
    }
}

/// Search open windows by app_id or title.
pub fn search_windows(query: &str) -> Vec<WindowResult> {
    let Some(state) = driftwm::snapshot() else {
        return Vec::new();
    };
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        // Return all windows when query is empty.
        return state
            .windows
            .iter()
            .filter(|w| !w.is_widget && !w.suspended)
            .map(|w| WindowResult {
                id: w.id,
                app_id: w.app_id.clone(),
                title: w.title.clone(),
                score: if w.is_focused { 100 } else { 0 },
            })
            .collect();
    }
    state
        .windows
        .iter()
        .filter(|w| !w.is_widget && !w.suspended)
        .map(|w| {
            let score = WindowResult::compute_score(&w.app_id, &w.title, &q);
            WindowResult {
                id: w.id,
                app_id: w.app_id.clone(),
                title: w.title.clone(),
                score: score + if w.is_focused { 50 } else { 0 },
            }
        })
        .filter(|r| r.score > 0)
        .collect()
}

/// Focus a window by its ID.
pub fn focus_window(id: u64) -> Result<(), String> {
    driftwm::focus(id)
}

/// Find the best matching window and focus it. Returns the window's app_id and title.
pub fn focus_by_name(query: &str) -> Result<(String, String), String> {
    let results = search_windows(query);
    let Some(best) = results.first() else {
        return Err(format!("No window matching '{query}'"));
    };
    focus_window(best.id)?;
    Ok((best.app_id.clone(), best.title.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_score() {
        assert_eq!(WindowResult::compute_score("firefox", "Mozilla Firefox", "firefox"), 1000);
        assert_eq!(WindowResult::compute_score("firefox", "Mozilla Firefox", "fire"), 500);
        assert_eq!(WindowResult::compute_score("firefox", "Mozilla Firefox", "fox"), 200);
        assert_eq!(WindowResult::compute_score("firefox", "Mozilla Firefox", "chrome"), 0);
    }
}
